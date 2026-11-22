//! `orrery ui preview <surface> --data x.json --width 80`: draw an A2UI surface
//! headless, the way the TUI draws it (plan 42 DX check, plan 50 step 5).
//!
//! The host's pipeline, in its order: a mod file is read and checked as the
//! host loads it (`orrery_harness::load_mod`: its shape, the surface against
//! the catalog, every expression, its feeds and rules), then `bind_checked`,
//! then the catalog drawer the TUI draws with (`orrery-cells`). The data model
//! is the mod's (`state`, empty `feeds`, `settings`, `host`) with `--data`
//! laid over it. A path the data never resolves is a warning, not a failure:
//! the binder draws it empty, and the host would too. The reach card goes to
//! stderr.
//!
//! Limits:
//! - Feeds are not fetched: `/feeds/<id>/rows` is empty unless `--data` gives
//!   it, and `/site` (an attached surface's host part) only from `--data`.
//! - `limits.componentBytes` and `limits.dataBytes` are not checked here.
//! - Colour is the ANSI-16 palette, not the TUI's truecolor themes; no focus
//!   is drawn and nothing is interactive.
//! - The dangling-path check reads absolute paths only (`/a`, `${/a}`), not
//!   relative ones inside a template.

use std::path::Path;

use orrery_ext_api::manifest::ExtensionManifest;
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
    let given = match data {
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
        mut model,
    } = found;
    if let (Some(m), Value::Object(over)) = (model.as_object_mut(), given) {
        m.extend(over);
    }
    let data = model;

    if let Err(e) = orrery_bind::check_structure(&structure, orrery_proto::CATALOG_IDS) {
        fail_with(
            Exit::Usage,
            &Report::failure(format!("`{id}`: the surface is refused at {e}"))
                .note("fix the surface at that JSON path; the catalog is listed in docs-site/extend/catalog.md"),
        );
    }
    for (at, pointer) in dangling(&structure, &data) {
        Report::warning(format!(
            "`{id}`: the path `{pointer}` resolves to nothing in the data model"
        ))
        .note(format!(
            "at `{at}` in the surface; it draws empty. Add it to the data, or fix the path"
        ))
        .eprint();
    }
    let node = match orrery_bind::bind_checked(&structure, &data, &orrery_bind::BindCtx::new(now)) {
        Ok(n) => n,
        Err(e) => fail_with(
            Exit::Usage,
            &Report::failure(format!(
                "`{id}`: the surface cannot bind this data model, at {e}"
            ))
            .note("fix the data the surface reads there, or the surface"),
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
            "`{id}` is hidden: its root is a `Show` whose `when` is false for this data"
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

/// A surface to preview: its name, its structure and its starting data model.
struct Found {
    id: String,
    structure: Value,
    model: Value,
}

fn find(cli: &Cli, component: &str, name: Option<&str>) -> Result<Found, Report> {
    let path = Path::new(component);
    if path.is_file() {
        if path.extension().is_some_and(|e| e == "toml") {
            let manifest = read_manifest(path)?;
            let Some(name) = name else {
                return Err(Report::failure(format!(
                    "{component} is a manifest: say which surface"
                ))
                .step(
                    "name one",
                    format!("orrery ui preview {component} --name <id>"),
                )
                .note(format!("it declares: {}", names(&manifest))));
            };
            return from_manifest(&manifest, path, name);
        }
        let stem = path
            .file_stem()
            .map_or_else(|| "surface".into(), |s| s.to_string_lossy().into_owned());
        let raw = read_json(path, "surface")?;
        // A mod file, a createSurface message, or a bare {catalogId, components}.
        if raw.get("a2ui").is_some() || raw.get("feeds").is_some() || raw.get("on").is_some() {
            let dir = path.parent().unwrap_or(Path::new("."));
            let file_name = path
                .file_name()
                .map(|f| f.to_string_lossy().into_owned())
                .unwrap_or_default();
            return from_mod(
                &format!("preview.{stem}"),
                dir,
                "preview",
                &stem,
                &file_name,
                &orrery_ext_api::RuntimeKind::Process,
            );
        }
        let structure = match raw.get("createSurface") {
            Some(c) => json!({ "catalogId": c["catalogId"], "components": c["components"] }),
            None => raw.clone(),
        };
        let model = raw
            .pointer("/createSurface/dataModel")
            .cloned()
            .unwrap_or_else(|| json!({}));
        return Ok(Found {
            id: format!("preview.{stem}"),
            structure,
            model,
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
            return from_manifest(&manifest, &s.manifest_path, comp);
        }
    }
    Err(unknown(component))
}

fn unknown(component: &str) -> Report {
    Report::failure(format!(
        "unknown surface `{component}`: no such file, and no installed extension declares it"
    ))
    .step(
        "preview a mod or a surface file",
        "orrery ui preview ./pr_board.json --data data.json",
    )
    .step(
        "or one from a manifest",
        "orrery ui preview ./orrery.toml --name <id>",
    )
    .step("or see what is installed", "orrery ext list")
}

fn names(m: &ExtensionManifest) -> String {
    if m.surfaces.is_empty() {
        "no surfaces".into()
    } else {
        m.surfaces.keys().cloned().collect::<Vec<_>>().join(", ")
    }
}

fn from_manifest(manifest: &ExtensionManifest, file: &Path, name: &str) -> Result<Found, Report> {
    let ext = manifest.name.to_string();
    if manifest.views.contains_key(name) {
        return Err(Report::failure(format!(
            "`{ext}.{name}` is a view (`entry`), which the ADE draws, not a JSON surface"
        ))
        .step("see it in the ADE", "orrery --ade"));
    }
    let Some(decl) = manifest.surfaces.get(name) else {
        return Err(Report::failure(format!(
            "unknown surface `{ext}.{name}`: {} declares no `[surface.{name}]`",
            file.display()
        ))
        .note(format!("it declares: {}", names(manifest))));
    };
    let dir = file.parent().unwrap_or(Path::new("."));
    from_mod(
        &format!("{ext}.{name}"),
        dir,
        &ext,
        name,
        &decl.path,
        &manifest.runtime,
    )
}

/// A mod file, loaded and checked as the host does; its reach card on stderr.
fn from_mod(
    id: &str,
    dir: &Path,
    ext: &str,
    name: &str,
    path: &str,
    runtime: &orrery_ext_api::RuntimeKind,
) -> Result<Found, Report> {
    let file = orrery_harness::load_mod(
        dir,
        ext,
        name,
        path,
        runtime,
        &orrery_config::Limits::default(),
    )
    .map_err(|why| {
        Report::failure(why)
            .note("fix the file at that JSON path; the format is in docs-site/extend/mods.md")
    })?;
    let mut card = Report::success(format!("`{id}` reaches:"));
    for line in file.reach().lines() {
        card = card.note(line);
    }
    card.eprint();
    let Some(create) = file.create() else {
        return Err(Report::failure(format!(
            "`{id}` has no surface (`a2ui`): it only reacts, so there is nothing to draw"
        )));
    };
    let feeds: serde_json::Map<String, Value> = file
        .feeds
        .keys()
        .map(|k| {
            (
                k.clone(),
                json!({ "rows": [], "count": 0, "status": "ok", "error": null, "at": null }),
            )
        })
        .collect();
    let mut model = json!({ "state": file.state, "feeds": feeds, "settings": {}, "host": {} });
    if let (Some(m), Some(Value::Object(dm))) = (model.as_object_mut(), &create.data_model) {
        m.extend(dm.clone());
    }
    Ok(Found {
        id: id.to_owned(),
        structure: create.structure(),
        model,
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

/// Every absolute path in `structure` the data does not resolve, with where
/// it is written: `{"@path": "/x"}` and `${/x}` in a `formatString`.
fn dangling(structure: &Value, data: &Value) -> Vec<(String, String)> {
    fn walk(v: &Value, data: &Value, at: &str, out: &mut Vec<(String, String)>) {
        let mut miss = |p: &str| {
            let hit = (at.to_owned(), p.to_owned());
            if p.starts_with('/') && data.pointer(p).is_none() && !out.contains(&hit) {
                out.push(hit);
            }
        };
        match v {
            Value::Object(m) => {
                if let Some(Value::String(p)) = m.get("@path") {
                    miss(p);
                }
                if m.get("@call").and_then(Value::as_str) == Some("formatString")
                    && let Some(t) = m
                        .get("args")
                        .and_then(|a| a.get("value"))
                        .and_then(Value::as_str)
                {
                    let mut rest = t.replace("\\${", "");
                    while let Some(i) = rest.find("${") {
                        let Some(end) = rest[i + 2..].find('}') else {
                            break;
                        };
                        miss(rest[i + 2..i + 2 + end].trim());
                        rest = rest[i + 3 + end..].to_owned();
                    }
                }
                for (k, x) in m {
                    walk(x, data, &format!("{at}/{k}"), out);
                }
            }
            Value::Array(a) => {
                for (i, x) in a.iter().enumerate() {
                    walk(x, data, &format!("{at}/{i}"), out);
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
/// a snapshot with the surface in the thread and its data model, and the store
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
        "# {id} - written by `orrery ui preview`: the surface `{id}` in the thread, bound to its data\n\
         # model under `{pointer}`. To add it to the set, put it in harness/clients/conformance and bump\n\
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

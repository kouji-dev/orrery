//! `orrery ext new <name> --view rust|tsx`: a Workspace extension with one view
//! for the desktop app and no process (decisions 0142, 0157).

use std::path::{Path, PathBuf};

use super::{check, crate_version, title, write_all};
use crate::exit::{Exit, fail_with};
use crate::style::Report;

/// The view SDK's own `Cargo.toml`: its version is what a Rust view asks for.
const VIEW_CARGO: &str = include_str!("../../../../../orrery-view/Cargo.toml");

/// What `--view` takes.
pub const VIEW_LANGS: [&str; 2] = ["rust", "tsx"];

/// `orrery ext new <name> --view rust|tsx`.
pub fn dispatch(name: &str, view: &str) -> ! {
    let dir = PathBuf::from(name);
    match scaffold(&dir, name, view) {
        Ok(written) => {
            let mut report = Report::success(format!(
                "wrote extension `{name}` with a {view} view in {}",
                dir.display()
            ));
            for f in &written {
                report = report.note(f.display().to_string());
            }
            if view == "rust" {
                report = report
                    .step(
                        "once, the target it builds for",
                        "rustup target add wasm32-wasip2",
                    )
                    .step(
                        "test its logic",
                        format!("cargo test --manifest-path {name}/views/panel/Cargo.toml"),
                    );
            }
            report
                .step("build and link it", format!("orrery ext dev ./{name}"))
                .note("then open Orrery Desktop to see it beside an agent")
                .eprint();
            Exit::Ok.exit()
        }
        Err(report) => fail_with(Exit::Usage, &report),
    }
}

/// Write a view extension into `dir`. Every file written, in order.
///
/// # Errors
///
/// A bad id, a view language this does not scaffold, a folder already there,
/// or a write that failed; each with the fix.
pub fn scaffold(dir: &Path, name: &str, view: &str) -> Result<Vec<PathBuf>, Report> {
    if !VIEW_LANGS.contains(&view) {
        return Err(
            Report::failure(format!("`--view {view}` is not scaffolded"))
                .note("rust (a WebAssembly component) or tsx (a JSX module)")
                .step("for example", format!("orrery ext new {name} --view tsx")),
        );
    }
    // The id and folder rules are the extension's, whatever its language.
    check(dir, name, "node")?;
    let files: Vec<(&str, String)> = if view == "rust" {
        vec![
            ("orrery.toml", manifest(name, view)),
            ("views/panel/Cargo.toml", cargo_toml(name)),
            ("views/panel/src/lib.rs", RUST_VIEW.to_owned()),
            (".gitignore", "views/panel/target/\n".to_owned()),
            ("README.md", readme(name, view)),
        ]
    } else {
        vec![
            ("orrery.toml", manifest(name, view)),
            ("views/panel.tsx", TSX_VIEW.to_owned()),
            ("README.md", readme(name, view)),
        ]
    };
    write_all(dir, files)
}

/// A placeholder that passes the listing rules, for the author to replace.
const DESCRIPTION: &str =
    "A panel beside the agent that counts presses; replace this line with what it shows.";

fn manifest(name: &str, view: &str) -> String {
    let entry = if view == "rust" {
        "entry = \"views/panel.wasm\"\n# The crate `orrery ext dev` builds into the entry above.\nrust  = \"views/panel\""
    } else {
        "entry = \"views/panel.tsx\""
    };
    format!(
        r#"# A Workspace extension with one view for the desktop app, and no process.
api     = "orrery-ext/2"
runtime = "none"

[extension]
id      = "{name}"
version = "0.1.0"

# What the extension list shows. The title is what a person calls it; the
# description is one sentence, 20 to 140 characters, saying what they get.
[listing]
title       = "{title}"
description = "{DESCRIPTION}"

# What its calls may reach, checked on every one, like
# spawn = ["git"] and read = ["workspace"].
[requires]

[surface.panel]
{entry}
place = "pane.right"
title = "{title}"
"#,
        title = title(name)
    )
}

fn cargo_toml(name: &str) -> String {
    let version = crate_version(VIEW_CARGO, "0.5.0");
    format!(
        r#"[package]
name = "{name}-panel"
version = "0.1.0"
edition = "2024"
publish = false

# A WebAssembly component: `orrery ext dev` builds it for wasm32-wasip2 and
# copies it to views/panel.wasm.
[lib]
crate-type = ["cdylib"]

[dependencies]
# The version this `orrery` was built with. Working on Orrery itself, or before
# it is on crates.io? Point at a checkout instead:
# orrery-view = {{ path = "<orrery>/harness/core/crates/orrery-view" }}
orrery-view = "{version}"

# Its own workspace, so it builds wherever the folder is.
[workspace]
"#
    )
}

const RUST_VIEW: &str = r#"//! The panel: a count and a button. `render` answers what to draw, `handle`
//! hears the presses; the desktop app draws it with its own components.

use orrery_view::{Event, Node, Value, View, button, json, text, view};

#[derive(Default)]
struct Panel {
    presses: u32,
}

impl Panel {
    fn label(&self) -> String {
        format!("Pressed {} times", self.presses)
    }
}

impl View for Panel {
    fn init(&mut self, _props: Value) {
        orrery_view::bind_key("p");
    }

    fn render(&self) -> Node {
        view()
            .style(json!({ "gap": 1 }))
            .child(text(self.label()))
            .child(button("Press").on("press", "press"))
            .child(text("p press"))
    }

    fn handle(&mut self, e: Event) {
        if e.handler == "press" || e.handler == "key:p" {
            self.presses += 1;
        }
    }
}

orrery_view::export_view!(Panel);

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_press_counts() {
        let mut panel = Panel::default();
        panel.handle(Event::new("press", "null"));
        panel.handle(Event::new("key:p", "null"));
        assert_eq!(panel.label(), "Pressed 2 times");
    }
}
"#;

const TSX_VIEW: &str = r#"// The panel: a count and a key. The desktop app draws it with its own components.
import { focused } from "@getorrery/app";
import { cleanup, keymap, signal, Text, View } from "@getorrery/app/ui";

export default function Panel() {
  const presses = signal(0);
  cleanup(keymap.bind("p", () => presses.update((n) => n + 1), { when: "notEditing" }));

  return (
    <View style={{ gap: 1 }}>
      <Text>{focused() ? `Beside ${focused()!.name}` : "Open an agent to see it beside it."}</Text>
      <Text>{`Pressed ${presses()} times`}</Text>
      <Text>p press</Text>
    </View>
  );
}
"#;

fn readme(name: &str, view: &str) -> String {
    let (edit, test, limits) = if view == "rust" {
        (
            "`views/panel/src/lib.rs` is the view: `render` answers a tree of components, `handle` hears the presses. `orrery ext dev` builds it to `views/panel.wasm`.",
            format!(
                "rustup target add wasm32-wasip2   # once\ncargo test --manifest-path {name}/views/panel/Cargo.toml\n"
            ),
            "- **The whole tree is sent after each change;** the desktop app diffs it. Page a very long list.\n- **Each call to the machine blocks the view** until it answers (at most 30 s): do little per event.\n- **Only the components the desktop app names;** no native widget of its own.\n- **`orrery-view` from crates.io** at the version this `orrery` was built with; `Cargo.toml` says how to use a checkout.",
        )
    } else {
        (
            "`views/panel.tsx` is the view: a component the desktop app draws, redrawn where it reads a signal.",
            String::new(),
            "- **Imports are files in this folder and `@getorrery/app`:** the desktop app compiles each file on its own, so a package from the registry cannot be imported.\n- **Types for the editor:** `pnpm add -D @getorrery/app`; the view runs without it. The published version follows harness releases, so a call newer than the published version is not in its types yet (see first-extension.md#types-for-a-views-editor).",
        )
    };
    format!(
        r#"# {name}

An Orrery extension with one view for the desktop app, beside the agent: a count you raise with `p`.
{edit}

## Build, link, see it

From the folder above this one:

```sh
{test}orrery ext dev ./{name}   # builds what needs building, then links the folder
# then open Orrery Desktop: the view is beside the agent, marked dev
```

A save reloads the view in place. `orrery ext dev --off {name}` takes the link away, never your files.

## Before you publish

- Replace `[listing] description` in `orrery.toml` with what a person gets, in one sentence.
- List what it runs and reads in `[requires]`: every call is checked against it.

## Limits

{limits}
- **No file, network or process of its own:** every call goes through the desktop app and `[requires]`.
"#
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Decision 0157: `--view rust|tsx` scaffolds a Workspace extension whose
    /// manifest validates; a Rust one names its crate.
    #[test]
    fn each_view_language_scaffolds_a_manifest_that_validates() {
        let root = tempfile::tempdir().expect("a temp dir");
        for view in VIEW_LANGS {
            let name = format!("count-{view}");
            let dir = root.path().join(&name);
            scaffold(&dir, &name, view)
                .unwrap_or_else(|r| panic!("{view} scaffolds: {}", r.render()));
            let text = std::fs::read_to_string(dir.join("orrery.toml")).expect("orrery.toml");
            let m = orrery_ext_api::ExtensionManifest::from_toml_str(&text, "orrery.toml")
                .unwrap_or_else(|e| panic!("{view}: {e}\n{text}"));
            let table: toml::Table = text.parse().expect("toml");
            let problems = orrery_ext_api::manifest::listing_problems(
                table["listing"]["title"].as_str().unwrap_or_default(),
                table["listing"]["description"].as_str().unwrap_or_default(),
            );
            assert!(problems.is_empty(), "{view}: {problems:?}");
            let readme = std::fs::read_to_string(dir.join("README.md")).expect("README");
            assert!(
                readme.contains("## Limits") && !readme.replace("pnpm ", "").contains("npm "),
                "{view}"
            );
            let panel = &m.views["panel"];
            if view == "rust" {
                assert_eq!(panel.lang(), orrery_ext_api::ViewLang::Wasm);
                let krate = dir.join(panel.rust.as_ref().expect("names its crate"));
                let cargo = std::fs::read_to_string(krate.join("Cargo.toml")).expect("Cargo.toml");
                let want = format!("orrery-view = \"{}\"", crate_version(VIEW_CARGO, "?"));
                assert!(cargo.contains(&want), "{cargo}");
                assert!(krate.join("src/lib.rs").is_file());
            } else {
                assert_eq!(panel.lang(), orrery_ext_api::ViewLang::Jsx);
                assert!(dir.join(&panel.entry).is_file(), "the entry is written");
            }
        }
        let go = scaffold(&root.path().join("x2"), "x2", "go").expect_err("go");
        assert!(go.render().contains("--view tsx"));
        assert!(
            scaffold(&root.path().join("count-tsx"), "count-tsx", "tsx").is_err(),
            "exists"
        );
    }
}

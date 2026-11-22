//! `orrery client new --from ratatui|ink <name>`: scaffold your own client
//! (decision 0093, plan 42 W3.3 and W4.1).
//!
//! Writes `<name>/` in the current directory: a Cargo project on the
//! `orrery-client-ratatui` library, or a pnpm project on `@getorrery/client-ink`,
//! with one example component, the `orrery.toml` that installs it as a
//! client, and a README. Nothing is built or installed; the README says how.
//!
//! The `draws` list and the library version are read from the shipped
//! client's own files at compile time, so a scaffold cannot drift from the
//! library it depends on.

use std::path::{Path, PathBuf};

use crate::args::{Cli, ClientCommand, ClientFrom};
use crate::exit::{Exit, fail_with};
use crate::style::Report;

/// The shipped client's manifest: its `draws` is what the library draws.
const SHIPPED_MANIFEST: &str = include_str!("../../../../../clients/ratatui/orrery.toml");
/// The library's own `Cargo.toml`: its `version` is what a scaffold asks for.
const LIBRARY_CARGO: &str = include_str!("../../../../../clients/ratatui/Cargo.toml");
/// The workspace's pins, for the `ratatui` a scaffold must match.
const WORKSPACE_CARGO: &str = include_str!("../../../../../../Cargo.toml");
/// The shipped Ink client's manifest: its `draws` is what `@getorrery/client-ink` draws.
const INK_MANIFEST: &str = include_str!("../../../../../clients/ink/orrery.toml");
/// `@getorrery/client-ink`'s `package.json`: its version, and the `ink`, `react`
/// and build tools a scaffold must match.
const INK_PACKAGE: &str = include_str!("../../../../../clients/ink/package.json");

/// `orrery client …`.
pub fn dispatch(_cli: &Cli, command: &ClientCommand) -> ! {
    let ClientCommand::New { from, name } = command;
    let dir = PathBuf::from(name);
    let (made, build) = match from {
        ClientFrom::Ratatui => (
            scaffold(&dir, name),
            format!("cd {name} && cargo build --release"),
        ),
        ClientFrom::Ink => (
            scaffold_ink(&dir, name),
            format!("cd {name} && pnpm install && pnpm run build"),
        ),
    };
    match made {
        Ok(written) => {
            let mut report = Report::success(format!("wrote your own client in {}", dir.display()));
            for f in &written {
                report = report.note(f.display().to_string());
            }
            report
                .step("build it", build)
                .step("install it", format!("orrery install ./{name}"))
                .step("use it", format!("orrery --ui {name}"))
                .eprint();
            Exit::Ok.exit()
        }
        Err(report) => fail_with(Exit::Usage, &report),
    }
}

fn library_version() -> String {
    toml_get(LIBRARY_CARGO, &["package", "version"]).unwrap_or_else(|| "0.1.0".into())
}

fn ratatui_version() -> String {
    toml_get(WORKSPACE_CARGO, &["workspace", "dependencies", "ratatui"])
        .unwrap_or_else(|| "0.30.2".into())
}

fn toml_get(text: &str, path: &[&str]) -> Option<String> {
    let root = toml::Value::Table(text.parse::<toml::Table>().ok()?);
    let mut v = &root;
    for k in path {
        v = v.get(k)?;
    }
    v.as_str().map(str::to_owned)
}

fn shipped_draws() -> Vec<String> {
    draws_of(SHIPPED_MANIFEST)
}

fn draws_of(manifest: &str) -> Vec<String> {
    let manifest: toml::Table = manifest.parse().unwrap_or_default();
    manifest
        .get("provides")
        .and_then(|p| p.get("clients"))
        .and_then(|c| c.get(0))
        .and_then(|c| c.get("draws"))
        .and_then(toml::Value::as_array)
        .map(|a| {
            a.iter()
                .filter_map(|d| d.as_str().map(str::to_owned))
                .collect()
        })
        .unwrap_or_default()
}

/// Whether `name` makes a crate, a binary and an extension id alike.
fn valid(name: &str) -> bool {
    name.starts_with(|c: char| c.is_ascii_lowercase())
        && name
            .chars()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-')
}

/// Write the project into `dir`. Every file written, in order.
///
/// # Errors
///
/// A report with the fix: a name that is not `lowercase-with-dashes`, a
/// directory that already exists, or a write that failed.
pub fn scaffold(dir: &Path, name: &str) -> Result<Vec<PathBuf>, Report> {
    check(dir, name, "ratatui")?;
    let kind = format!("{name}.card");
    let draws = draws_toml(shipped_draws(), &kind);
    write(
        dir,
        [
            ("Cargo.toml", cargo_toml(name)),
            ("src/main.rs", main_rs(&kind)),
            ("orrery.toml", orrery_toml(name, &draws)),
            ("README.md", readme(name, &kind)),
        ],
    )
}

/// `--from ink`: a pnpm project on `@getorrery/client-ink` in `dir`. Every file
/// written, in order.
///
/// # Errors
///
/// As [`scaffold`].
pub fn scaffold_ink(dir: &Path, name: &str) -> Result<Vec<PathBuf>, Report> {
    check(dir, name, "ink")?;
    let kind = format!("{name}.card");
    let draws = draws_toml(draws_of(INK_MANIFEST), &kind);
    write(
        dir,
        [
            ("package.json", ink_package_json(name)),
            ("tsconfig.json", INK_TSCONFIG.to_owned()),
            ("src/main.tsx", ink_main_tsx(&kind)),
            ("orrery.toml", ink_orrery_toml(name, &draws)),
            ("README.md", ink_readme(name, &kind)),
        ],
    )
}

/// A name that names a client, in a folder that does not exist yet.
fn check(dir: &Path, name: &str, from: &str) -> Result<(), Report> {
    if !valid(name) {
        return Err(Report::failure(format!("`{name}` cannot name a client"))
            .note("lowercase letters, digits and dashes, starting with a letter: it names the package, the executable and the extension")
            .step("for example", format!("orrery client new --from {from} acme-client")));
    }
    if dir.exists() {
        return Err(Report::failure(format!("{} already exists", dir.display()))
            .note("nothing here overwrites a folder: pick another name, or move it aside")
            .step(
                "another name",
                format!("orrery client new --from {from} {name}-2"),
            ));
    }
    Ok(())
}

/// The library's `draws` plus `kind`, as the inside of a TOML array.
fn draws_toml(shipped: Vec<String>, kind: &str) -> String {
    shipped
        .into_iter()
        .chain([kind.to_owned()])
        .map(|d| format!("\"{d}\""))
        .collect::<Vec<_>>()
        .chunks(8)
        .map(|c| c.join(", "))
        .collect::<Vec<_>>()
        .join(",\n         ")
}

fn write<const N: usize>(dir: &Path, files: [(&str, String); N]) -> Result<Vec<PathBuf>, Report> {
    let mut written = Vec::new();
    for (rel, text) in files {
        let path = dir.join(rel);
        let made = path
            .parent()
            .map_or(Ok(()), std::fs::create_dir_all)
            .and_then(|()| std::fs::write(&path, text));
        if let Err(e) = made {
            return Err(Report::failure(format!("could not write {}: {e}", path.display()))
                .note("check the folder is writable, then remove the half-written one and run it again"));
        }
        written.push(path);
    }
    Ok(written)
}

fn cargo_toml(name: &str) -> String {
    let lib = library_version();
    let ratatui = ratatui_version();
    format!(
        r#"[package]
name = "{name}"
version = "0.1.0"
edition = "2024"
publish = false

[dependencies]
# The Orrery TUI as a library (decision 0093), semver: a minor release keeps
# your client building. Not on crates.io yet, so it comes from the Orrery
# repository at that version. To build against a checkout instead:
#   orrery-client-ratatui = {{ path = "<checkout>/harness/clients/ratatui" }}
orrery-client-ratatui = {{ git = "https://github.com/kouji-dev/orrery", version = "{lib}" }}
# The same ratatui the library draws with: its `Line` is what a component returns.
ratatui = "{ratatui}"
serde_json = "1"

# Its own workspace, so it builds wherever the folder is.
[workspace]
"#
    )
}

fn main_rs(kind: &str) -> String {
    format!(
        r#"//! Your own Orrery client: everything the built-in TUI draws, plus your
//! components (decision 0093). Each is keyed by an element id, and draws a
//! `custom` node or surface of that kind from its props; any other kind keeps
//! the fallback the sender gave.

use orrery_client_ratatui::Client;
use ratatui::style::{{Color, Style, Stylize}};
use ratatui::text::{{Line, Span}};
use serde_json::Value;

/// `{kind}`: a title and a bar, from `{{"title": "...", "done": 3, "total": 8}}`.
fn card(props: &Value, width: u16) -> Vec<Line<'static>> {{
    let title = props["title"].as_str().unwrap_or("untitled").to_owned();
    let done = props["done"].as_u64().unwrap_or(0);
    let total = props["total"].as_u64().unwrap_or(0).max(1);
    let bar = usize::from(width.saturating_sub(10));
    let filled = (bar as u64 * done.min(total) / total) as usize;
    vec![
        Line::from(Span::styled(title, Style::new().bold())),
        Line::from(vec![
            Span::styled("█".repeat(filled), Style::new().fg(Color::Green)),
            Span::raw("░".repeat(bar - filled)),
            Span::raw(format!(" {{done}}/{{total}}")),
        ]),
    ]
}}

fn main() -> std::process::ExitCode {{
    Client::builder().component("{kind}", card).run()
}}
"#
    )
}

fn orrery_toml(name: &str, draws: &str) -> String {
    format!(
        r#"# Your own client (decision 0093): the Orrery TUI library plus your
# components, installed like any client. Build first (`cargo build --release`),
# then copy target/release/{name}[.exe] beside this file and `orrery install .`

[extension]
api = "orrery-ext/1"
name = "{name}"
version = "0.1.0"
runtime = "process"

[process]
command = "./{name}"

[[provides.clients]]
id = "{name}"
label = "{name}"
role = "human"
entry = "{name}"
# Every element it draws: the library's whole set (the required ones
# included), plus each kind you registered. A kind no installed extension
# declares is reported, not refused.
draws = [{draws}]

[grants]
client = ["draw", "consent", "tty"]
"#
    )
}

fn readme(name: &str, kind: &str) -> String {
    format!(
        r#"# {name}

Your own Orrery client: the built-in TUI as a library, plus your components
(decision 0093). The guide is the docs page "Build your own client"
(`docs-site/extend/your-own-client.md` in the Orrery repository).

## Build and install

```sh
cargo build --release
cp target/release/{name} .      # {name}.exe on Windows
orrery install .
orrery --ui {name}
```

## Add a component

A component draws one element id from its props:

```rust
Client::builder()
    .component("{kind}", card)      // fn(&serde_json::Value, u16) -> Vec<Line<'static>>
    .run()
```

Add the id to `draws` in `orrery.toml`. The extension that sends it declares it
with `[[provides.elements]]` (an id, a props schema and a fallback), so every
other client still draws something.

## Limits

- A rebuild on each Orrery upgrade you take: the library is compiled in.
- Your component draws only in this client; the ADE and Cloud web draw the fallback.
- In the full screen its lines are drawn in the theme's colours (styles are
  dropped) and wrap when it sits inside a `box` or a `row`.
"#
    )
}

/// A field of `@getorrery/client-ink`'s `package.json` (`["version"]`, or a dependency's range).
fn ink_field(path: &[&str], or: &str) -> String {
    let package = serde_json::from_str::<serde_json::Value>(INK_PACKAGE).unwrap_or_default();
    path.iter()
        .fold(&package, |v, k| &v[*k])
        .as_str()
        .map_or_else(|| or.to_owned(), str::to_owned)
}

fn ink_dep(section: &str, name: &str, or: &str) -> String {
    ink_field(&[section, name], or)
}

fn ink_library_version() -> String {
    ink_field(&["version"], "0.1.0")
}

fn ink_package_json(name: &str) -> String {
    let lib = ink_library_version();
    let package = serde_json::json!({
        "name": name,
        "version": "0.1.0",
        "private": true,
        "type": "module",
        "engines": { "node": ">=20.19" },
        "scripts": {
            // One file, as the shipped client is: the host runs `node dist/main.js`.
            "build": "esbuild src/main.tsx --bundle --platform=node --format=esm --target=node20 \
    --alias:react-devtools-core=@getorrery/client-ink/src/devtools-stub.ts \
    --banner:js=\"import{createRequire as __cr}from'node:module';const require=__cr(import.meta.url);\" \
    --external:@resvg/resvg-js --outfile=dist/main.js",
            "typecheck": "tsc --noEmit"
        },
        "dependencies": {
            // Semver (decision 0093): a minor release keeps this client building.
            "@getorrery/client-ink": format!("^{lib}"),
            "ink": ink_dep("dependencies", "ink", "^5.1.0"),
            "react": ink_dep("dependencies", "react", "^18.3.1")
        },
        "devDependencies": {
            "@types/node": ink_dep("devDependencies", "@types/node", "^22.10.0"),
            "@types/react": ink_dep("devDependencies", "@types/react", "^18.3.12"),
            "esbuild": ink_dep("devDependencies", "esbuild", "^0.25.12"),
            "typescript": ink_dep("devDependencies", "typescript", "^5.9.3")
        }
    });
    let mut text = serde_json::to_string_pretty(&package).unwrap_or_default();
    text.push('\n');
    text
}

const INK_TSCONFIG: &str = r#"{
  "compilerOptions": {
    "target": "ES2022",
    "module": "ESNext",
    "moduleResolution": "bundler",
    "lib": ["ES2022"],
    "types": ["node"],
    "jsx": "react-jsx",
    "strict": true,
    "noEmit": true,
    "resolveJsonModule": true,
    "skipLibCheck": true
  },
  "include": ["src"]
}
"#;

fn ink_main_tsx(kind: &str) -> String {
    r#"/**
 * Your own Orrery client: everything the built-in Ink TUI draws, plus your
 * components (decision 0093). Each is keyed by an element id, and draws a
 * `custom` node or surface of that kind from its props; any other kind keeps
 * the fallback the sender gave.
 */

import { createClient, type ComponentProps } from "@getorrery/client-ink";
import { Box, Text } from "ink";

/** `__KIND__`: a title and a bar, from `{"title": "...", "done": 3, "total": 8}`. */
function Card({ props, width }: ComponentProps) {
  const title = typeof props["title"] === "string" ? props["title"] : "untitled";
  const done = Number(props["done"]) || 0;
  const total = Math.max(Number(props["total"]) || 0, 1);
  const bar = Math.max(width - 10, 0);
  const filled = Math.floor((bar * Math.min(done, total)) / total);
  return (
    <Box flexDirection="column">
      <Text bold>{title}</Text>
      <Text>
        <Text color="green">{"█".repeat(filled)}</Text>
        {"░".repeat(bar - filled)} {done}/{total}
      </Text>
    </Box>
  );
}

void createClient({ components: { "__KIND__": Card } }).run();
"#
    .replace("__KIND__", kind)
}

fn ink_orrery_toml(name: &str, draws: &str) -> String {
    format!(
        r#"# Your own client (decision 0093): the Orrery Ink TUI library plus your
# components, installed like any client. Build first (`pnpm install && pnpm run
# build`), then `orrery install .`

[extension]
api = "orrery-ext/1"
name = "{name}"
version = "0.1.0"
runtime = "node"

[[provides.clients]]
id = "{name}"
label = "{name}"
role = "human"
entry = "dist/main.js"
# Every element it draws: the library's whole set (the required ones
# included), plus each kind you registered. A kind no installed extension
# declares is reported, not refused.
draws = [{draws}]

[grants]
client = ["draw", "consent", "tty"]
"#
    )
}

fn ink_readme(name: &str, kind: &str) -> String {
    format!(
        r#"# {name}

Your own Orrery client: the built-in Ink TUI as a library, plus your components
(decision 0093). The guide is the docs page "Build your own client"
(`docs-site/extend/your-own-client.md` in the Orrery repository).

## Build and install

`@getorrery/client-ink` is not on npm yet: link a checkout of the Orrery
repository (built once with `pnpm install` at its root) first.

```sh
pnpm add link:<orrery-checkout>/harness/clients/ink
pnpm install
pnpm run build
orrery install .
orrery --ui {name}
```

## Add a component

A component is an Ink/React component that draws one element id from its props:

```tsx
createClient({{ components: {{ "{kind}": Card }} }}).run();   // Card({{ props, width }})
```

Add the id to `draws` in `orrery.toml`. The extension that sends it declares it
with `[[provides.elements]]` (an id, a props schema and a fallback), so every
other client still draws something.

## Limits

- A rebuild on each Orrery upgrade you take: the library is bundled in.
- Your component draws only in this client; the ADE and Cloud web draw the fallback.
- In the full screen it is drawn as plain text (colours and styles dropped), and
  its first frame shows the fallback until the screen's next tick.
- A key that is not `<ext>.<name>` is refused when the client starts, with the fix.
"#
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn scaffold_writes_the_project_and_refuses_an_existing_dir() {
        let root = tempfile::tempdir().expect("a temp dir");
        let dir = root.path().join("acme-client");
        let written = scaffold(&dir, "acme-client")
            .unwrap_or_else(|r| panic!("it scaffolds: {}", r.render()));
        assert_eq!(written.len(), 4);
        let cargo = std::fs::read_to_string(dir.join("Cargo.toml")).expect("Cargo.toml");
        assert!(
            cargo.contains(&format!("version = \"{}\"", library_version())),
            "{cargo}"
        );
        let main = std::fs::read_to_string(dir.join("src/main.rs")).expect("main.rs");
        assert!(
            main.contains(".component(\"acme-client.card\", card)"),
            "{main}"
        );
        let manifest: toml::Table = std::fs::read_to_string(dir.join("orrery.toml"))
            .expect("orrery.toml")
            .parse()
            .expect("the manifest parses");
        let draws = manifest["provides"]["clients"][0]["draws"]
            .as_array()
            .expect("draws");
        assert!(
            draws.iter().any(|d| d.as_str() == Some("consent")),
            "the required set is kept"
        );
        assert!(draws.iter().any(|d| d.as_str() == Some("acme-client.card")));
        assert!(dir.join("README.md").is_file());

        let Err(again) = scaffold(&dir, "acme-client") else {
            panic!("an existing dir is refused")
        };
        assert!(again.render().contains("already exists"));
        assert!(
            scaffold(&root.path().join("x"), "Acme Client").is_err(),
            "a bad name is refused"
        );
    }

    #[test]
    fn scaffold_ink_writes_the_project_and_refuses_an_existing_dir() {
        let root = tempfile::tempdir().expect("a temp dir");
        let dir = root.path().join("acme-ink");
        let written = scaffold_ink(&dir, "acme-ink")
            .unwrap_or_else(|r| panic!("it scaffolds: {}", r.render()));
        assert_eq!(written.len(), 5);
        let package: serde_json::Value = serde_json::from_str(
            &std::fs::read_to_string(dir.join("package.json")).expect("package.json"),
        )
        .expect("valid JSON");
        assert_eq!(package["name"], "acme-ink");
        assert_eq!(
            package["dependencies"]["@getorrery/client-ink"],
            format!("^{}", ink_library_version())
        );
        assert!(
            package["dependencies"]["ink"].is_string()
                && package["dependencies"]["react"].is_string()
        );
        let build = package["scripts"]["build"]
            .as_str()
            .expect("a build script");
        assert!(
            build.contains("src/main.tsx") && build.contains("dist/main.js"),
            "{build}"
        );
        assert!(
            !build.contains("npm ") && !build.contains("npx "),
            "pnpm only: {build}"
        );
        let main = std::fs::read_to_string(dir.join("src/main.tsx")).expect("main.tsx");
        assert!(
            main.contains(r#"createClient({ components: { "acme-ink.card": Card } }).run()"#),
            "{main}"
        );
        let manifest: toml::Table = std::fs::read_to_string(dir.join("orrery.toml"))
            .expect("orrery.toml")
            .parse()
            .expect("the manifest parses");
        assert_eq!(manifest["extension"]["runtime"].as_str(), Some("node"));
        let client = &manifest["provides"]["clients"][0];
        assert_eq!(client["entry"].as_str(), Some("dist/main.js"));
        let draws = client["draws"].as_array().expect("draws");
        assert!(
            draws.iter().any(|d| d.as_str() == Some("consent")),
            "the required set is kept"
        );
        assert!(
            draws.iter().any(|d| d.as_str() == Some("custom")),
            "Ink's own set, not ratatui's"
        );
        assert!(draws.iter().any(|d| d.as_str() == Some("acme-ink.card")));
        assert!(dir.join("tsconfig.json").is_file() && dir.join("README.md").is_file());

        let Err(again) = scaffold_ink(&dir, "acme-ink") else {
            panic!("an existing dir is refused")
        };
        let again = again.render();
        assert!(
            again.contains("already exists") && again.contains("--from ink"),
            "{again}"
        );
        assert!(
            scaffold_ink(&root.path().join("y"), "Acme Ink").is_err(),
            "a bad name is refused"
        );
    }
}

//! `orrery ext new <name> [--lang node|rust|python]`: scaffold an extension,
//! as `orrery client new` scaffolds a client (audit item 85).
//!
//! Writes `<name>/` in the current directory: an `orrery.toml` with its
//! `[listing]`, one tool `hello`, a test the way the examples test and a README.
//! Nothing is built or installed; the README and the report say how.
//!
//! `--view rust|tsx` writes a Workspace extension with one view for the desktop app
//! instead (decisions 0142, 0157): no process, one `[surface.panel]`.

use std::path::{Path, PathBuf};

use crate::exit::{Exit, fail_with};
use crate::style::Report;

mod view;
pub use view::dispatch as dispatch_view;

/// The SDK's own `Cargo.toml`: its version is what a Rust scaffold asks for.
const SDK_CARGO: &str = include_str!("../../../../orrery-ext-sdk/Cargo.toml");

/// What `--lang` takes, first the default.
pub const LANGS: [&str; 3] = ["node", "rust", "python"];

/// `orrery ext new`.
pub fn dispatch(name: &str, lang: &str) -> ! {
    let dir = PathBuf::from(name);
    match scaffold(&dir, name, lang) {
        Ok(written) => {
            let mut report = Report::success(format!(
                "wrote extension `{name}` ({lang}) in {}",
                dir.display()
            ));
            for f in &written {
                report = report.note(f.display().to_string());
            }
            let (build, test) = commands(name, lang);
            if let Some(build) = build {
                report = report.step("build it", build);
            }
            report
                .step("run its test", test)
                .step("check it loads", format!("orrery ext test ./{name}"))
                .step("install it", format!("orrery install ./{name} --link"))
                .eprint();
            Exit::Ok.exit()
        }
        Err(report) => fail_with(Exit::Usage, &report),
    }
}

/// How it is built (when it is) and how its own test runs, from its folder's
/// parent: no `cd`, so the commands after them still run from there.
fn commands(name: &str, lang: &str) -> (Option<String>, String) {
    match lang {
        "rust" => (
            Some(format!(
                "cargo build --release --manifest-path {name}/Cargo.toml && cp {name}/target/release/{name} {name}/   # {name}.exe on Windows"
            )),
            format!("cargo test --manifest-path {name}/Cargo.toml"),
        ),
        "python" => (None, format!("python -m unittest discover -s {name}/test")),
        _ => (None, format!("node --test {name}/test/hello.test.mjs")),
    }
}

/// Write the extension into `dir`. Every file written, in order.
///
/// # Errors
///
/// A report with the fix: a name that breaks the id rules, a language this
/// does not scaffold, a folder that already exists, or a write that failed.
pub fn scaffold(dir: &Path, name: &str, lang: &str) -> Result<Vec<PathBuf>, Report> {
    check(dir, name, lang)?;
    let manifest = manifest(name, lang);
    let readme = readme(name, lang);
    let files: Vec<(&str, String)> = match lang {
        "rust" => vec![
            ("orrery.toml", manifest),
            ("Cargo.toml", cargo_toml(name)),
            ("src/main.rs", RUST_MAIN.to_owned()),
            (".gitignore", format!("target/\n/{name}\n/{name}.exe\n")),
            ("README.md", readme),
        ],
        "python" => vec![
            ("orrery.toml", manifest),
            ("main.py", PYTHON_MAIN.replace("__NAME__", name)),
            ("test/test_hello.py", PYTHON_TEST.to_owned()),
            (".gitignore", "__pycache__/\n".to_owned()),
            ("README.md", readme),
        ],
        _ => vec![
            ("orrery.toml", manifest),
            ("package.json", node_package(name)),
            ("index.mjs", NODE_INDEX.replace("__NAME__", name)),
            ("hello.mjs", NODE_HELLO.to_owned()),
            ("test/hello.test.mjs", NODE_TEST.to_owned()),
            // `orrery ext test` and a session vendor the SDK here.
            (".gitignore", "node_modules/\n".to_owned()),
            ("README.md", readme),
        ],
    };
    write_all(dir, files)
}

/// Write each `(path, text)` under `dir`. Every file written, in order.
fn write_all(dir: &Path, files: Vec<(&str, String)>) -> Result<Vec<PathBuf>, Report> {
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

/// Lowercase words joined by `-` (the listing rules): `word-count`, `jira2`.
fn is_id(name: &str) -> bool {
    name.starts_with(|c: char| c.is_ascii_lowercase())
        && name.split('-').all(|w| {
            !w.is_empty()
                && w.chars()
                    .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit())
        })
}

/// A name that is an id, a language this scaffolds, a folder not there yet.
fn check(dir: &Path, name: &str, lang: &str) -> Result<(), Report> {
    if !LANGS.contains(&lang) {
        return Err(Report::failure(format!("`--lang {lang}` is not scaffolded"))
            .note("node, rust or python; any other language speaks the protocol itself (docs: Without an SDK)")
            .step("for example", format!("orrery ext new {name} --lang node")));
    }
    // 2 to 32: the id, title-cased, is the listing's title.
    if !is_id(name) || !(2..=32).contains(&name.len()) {
        return Err(Report::failure(format!("`{name}` cannot be an extension id"))
            .note("lowercase words joined by `-`, starting with a letter, 2 to 32 characters: it names the folder, the extension and its tools")
            .step("for example", format!("orrery ext new word-count --lang {lang}")));
    }
    if let Some(rest) = name.strip_prefix("orrery-") {
        return Err(Report::failure(format!("`{name}` starts with `orrery-`"))
            .note("an id never carries the product's name: every extension here is an Orrery one")
            .step(
                "drop the prefix",
                format!("orrery ext new {rest} --lang {lang}"),
            ));
    }
    if dir.exists() {
        return Err(Report::failure(format!("{} already exists", dir.display()))
            .note("nothing here overwrites a folder: pick another name, or move it aside")
            .step(
                "another name",
                format!("orrery ext new {name}-2 --lang {lang}"),
            ));
    }
    Ok(())
}

/// `word-count` as a person calls it: `Word count`.
fn title(name: &str) -> String {
    let words = name.replace('-', " ");
    let mut chars = words.chars();
    chars
        .next()
        .map(|c| c.to_ascii_uppercase().to_string() + chars.as_str())
        .unwrap_or_default()
}

/// A placeholder that passes the listing rules, for the author to replace.
const DESCRIPTION: &str = "Greets someone by name; replace this line with what your tools do.";

fn manifest(name: &str, lang: &str) -> String {
    let (runtime, process) = match lang {
        "rust" => (
            "process",
            format!(
                "\n# Its own process: the executable built from this folder, copied beside\n# this file.\n[process]\ncommand = \"./{name}\"\nchannel = \"pipe\"\n"
            ),
        ),
        "python" => ("python", String::new()),
        _ => ("node", String::new()),
    };
    format!(
        r#"api     = "orrery-ext/2"
runtime = "{runtime}"

[extension]
id      = "{name}"
version = "0.1.0"

[provides]
tools = ["hello"]

# What the extension list shows. The title is what a person calls it; the
# description is one sentence, 20 to 140 characters, saying what they get.
[listing]
title       = "{title}"
description = "{DESCRIPTION}"
{process}"#,
        title = title(name)
    )
}

fn node_package(name: &str) -> String {
    let mut text = serde_json::to_string_pretty(&serde_json::json!({
        "name": name,
        "version": "0.1.0",
        "private": true,
        "type": "module",
        "scripts": { "test": "node --test" }
    }))
    .unwrap_or_default();
    text.push('\n');
    text
}

const NODE_INDEX: &str = r#"// `__NAME__`: one tool, `hello`. `node index.mjs` is all the host runs, and it
// puts `@getorrery/ext` in node_modules beside this file before it starts.

import { defineExtension } from "@getorrery/ext";
import { greet } from "./hello.mjs";

export default defineExtension({
  tools: {
    hello: {
      description: "Say hello to someone by name.",
      input: {
        type: "object",
        properties: { name: { type: "string", description: "Who to greet." } },
        required: ["name"],
      },
      async run({ name }, ctx) {
        return ctx.ui.text(greet(name));
      },
    },
  },
});
"#;

const NODE_HELLO: &str = r#"// The tool's work, apart from the SDK, so a test needs nothing installed.
export function greet(name) {
  return `hello, ${name}`;
}
"#;

const NODE_TEST: &str = r#"import { test } from "node:test";
import assert from "node:assert/strict";
import { greet } from "../hello.mjs";

test("hello greets by name", () => {
  assert.equal(greet("Ada"), "hello, Ada");
});
"#;

fn sdk_version() -> String {
    crate_version(SDK_CARGO, "0.4.0")
}

/// `[package] version` of a `Cargo.toml`, or `fallback`.
fn crate_version(cargo: &str, fallback: &str) -> String {
    cargo
        .parse::<toml::Table>()
        .ok()
        .and_then(|t| {
            t.get("package")?
                .get("version")?
                .as_str()
                .map(str::to_owned)
        })
        .unwrap_or_else(|| fallback.to_owned())
}

fn cargo_toml(name: &str) -> String {
    let sdk = sdk_version();
    format!(
        r#"[package]
name = "{name}"
version = "0.1.0"
edition = "2024"
publish = false

[dependencies]
orrery-ext-sdk = "{sdk}"
orrery-ext-api = "{sdk}"
orrery-proto = "{sdk}"
async-trait = "0.1"
serde_json = "1"

[dev-dependencies]
tokio = {{ version = "1", features = ["macros", "rt"] }}

# Its own workspace, so it builds wherever the folder is.
[workspace]
"#
    )
}

const RUST_MAIN: &str = r#"//! One tool, `hello`, served as its own process.

use async_trait::async_trait;
use orrery_ext_api::{CallCtx, HostError, NativeExtension, ToolDef};
use orrery_proto::Outcome;
use serde_json::{Value, json};

/// The manifest the host reads, compiled in so the two cannot drift.
const MANIFEST: &str = include_str!("../orrery.toml");

struct Hello;

#[async_trait]
impl NativeExtension for Hello {
    fn manifest(&self) -> &str {
        MANIFEST
    }

    fn tools(&self) -> Vec<ToolDef> {
        vec![
            ToolDef::new("hello")
                .described("Say hello to someone by name.")
                .with_schema(json!({
                    "type": "object",
                    "properties": { "name": { "type": "string", "description": "Who to greet." } },
                    "required": ["name"]
                })),
        ]
    }

    async fn call(&self, tool: &str, input: Value, ctx: &CallCtx) -> Result<Outcome, HostError> {
        match tool {
            "hello" => {
                let text = format!("hello, {}", input["name"].as_str().unwrap_or("there"));
                Ok(Outcome::Ok {
                    surface: Some(ctx.ui.text(text.clone())),
                    value: Some(Value::String(text)),
                })
            }
            other => Err(HostError::NoSuchTool {
                ext: ctx.ext.clone(),
                tool: other.to_owned(),
            }),
        }
    }
}

fn main() {
    orrery_ext_sdk::serve(Hello);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn hello_greets_by_name() {
        let harness = orrery_ext_api::testing::load_for_test(MANIFEST, &[]).expect("the manifest loads");
        let out = Hello
            .call("hello", json!({ "name": "Ada" }), &harness.ctx("hello"))
            .await
            .expect("it answers");
        assert!(matches!(out, Outcome::Ok { value: Some(v), .. } if v == "hello, Ada"));
    }
}
"#;

const PYTHON_MAIN: &str = r#"# __NAME__: one tool, `hello {name}` -> "hello, <name>", in Python with no SDK.
# Wire: JSON-RPC 2.0 over stdin/stdout with Content-Length framing. stdout is
# the protocol: log to stderr. Stdlib only.

import json
import sys

METHOD_NOT_FOUND = -32601

HELLO = {
    "name": "hello",
    "description": "Say hello to someone by name.",
    "input_schema": {
        "type": "object",
        "properties": {"name": {"type": "string", "description": "Who to greet."}},
        "required": ["name"],
    },
}


def frame(message):
    body = json.dumps(message).encode("utf-8")
    return b"Content-Length: %d\r\n\r\n" % len(body) + body


def read_message(stream):
    """One framed message, or None at the end of input."""
    length = None
    while True:
        line = stream.readline()
        if not line:
            return None
        line = line.strip()
        if not line:
            break
        name, _, value = line.partition(b":")
        if name.strip().lower() == b"content-length":
            length = int(value.strip())
    if length is None:
        raise ValueError("a message arrived with no Content-Length header")
    return json.loads(stream.read(length).decode("utf-8"))


def answer(method, params):
    """The result for one host request, or None for a method not handled."""
    if method == "ext/load":
        return {"tools": [HELLO], "problems": []}
    if method == "tool/call":
        if params.get("tool") != "hello":
            return {"outcome": {"t": "failed", "code": "no-such-tool", "message": "no tool `%s`" % params.get("tool")}}
        return {"outcome": {"t": "ok", "value": "hello, %s" % params["input"]["name"]}}
    if method == "$/ping":
        return {}
    return None


def main(stdin=sys.stdin.buffer, stdout=sys.stdout.buffer):
    def send(message):
        stdout.write(frame(message))
        stdout.flush()

    while True:
        msg = read_message(stdin)
        if msg is None:
            return
        method, ident = msg.get("method"), msg.get("id")
        if method is None or ident is None:
            continue
        if method == "ext/shutdown":
            send({"jsonrpc": "2.0", "id": ident, "result": None})
            return
        result = answer(method, msg.get("params") or {})
        if result is None:
            send({"jsonrpc": "2.0", "id": ident, "error": {"code": METHOD_NOT_FOUND, "message": "no such method: %s" % method}})
        else:
            send({"jsonrpc": "2.0", "id": ident, "result": result})


if __name__ == "__main__":
    main()
"#;

const PYTHON_TEST: &str = r#"# Starts main.py as the host does (a child process, framed JSON-RPC on stdio).
# Run from the extension's folder: python -m unittest discover -s test

import io
import os
import subprocess
import sys
import unittest

ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
sys.path.insert(0, ROOT)

import main  # noqa: E402


def run(*messages):
    proc = subprocess.run(
        [sys.executable, os.path.join(ROOT, "main.py")],
        input=b"".join(main.frame(m) for m in messages),
        capture_output=True,
        timeout=10,
    )
    out, replies = io.BytesIO(proc.stdout), []
    while True:
        msg = main.read_message(out)
        if msg is None:
            return replies
        replies.append(msg)


def req(ident, method, params=None):
    return {"jsonrpc": "2.0", "id": ident, "method": method, "params": params or {}}


class Hello(unittest.TestCase):
    def test_load_registers_hello(self):
        replies = run(req(1, "ext/load", {"config": {}, "declared": True}))
        self.assertEqual([t["name"] for t in replies[0]["result"]["tools"]], ["hello"])

    def test_hello_greets_by_name(self):
        replies = run(req(2, "tool/call", {"call": "c1", "tool": "hello", "input": {"name": "Ada"}}))
        self.assertEqual(replies[0]["result"]["outcome"], {"t": "ok", "value": "hello, Ada"})


if __name__ == "__main__":
    unittest.main()
"#;

fn readme(name: &str, lang: &str) -> String {
    let (build, test) = commands(name, lang);
    let build = build.map_or_else(String::new, |b| format!("{b}\n"));
    let edit = match lang {
        "rust" => "`src/main.rs` holds the tool; its test is at the end of the file.",
        "python" => {
            "`main.py` speaks the protocol itself; `test/test_hello.py` starts it as the host does."
        }
        _ => {
            "`index.mjs` declares the tool; `hello.mjs` does its work, so `test/hello.test.mjs` needs nothing installed."
        }
    };
    let limits = match lang {
        "rust" => {
            "- **A rebuild per platform:** the executable is compiled; copy it beside `orrery.toml` after each build.\n- **SDK from crates.io:** `Cargo.toml` asks for the SDK version this `orrery` was built with."
        }
        "python" => {
            "- **No SDK:** no typed `ctx`, no hooks, no cancellation; each is a request you write yourself.\n- **One call at a time:** a slow tool blocks pings, and the host counts unanswered pings as a hang.\n- **Python on PATH as `python`,** 3.8 or newer. A stray `print` to stdout corrupts the protocol."
        }
        _ => {
            "- **Node on PATH,** 20 or newer. `@getorrery/ext` is put in `node_modules` by the host; `node --test` alone does not need it.\n- **ESM only:** `index.mjs` is what the host starts."
        }
    };
    format!(
        r#"# {name}

An Orrery extension with one tool, `hello`, that greets someone by name.
{edit}

## Run, test, install

From the folder above this one:

```sh
{build}{test}
orrery ext test ./{name}              # loads it with a mock host: no model, no network
orrery install ./{name} --link        # a link: your edits are live at the next session
```

Then ask for it in `orrery`: "Say hello to Ada" calls `{name}.hello`.

## Before you publish

- Replace `[listing] description` in `orrery.toml` with what a person gets, in one sentence.
- Rename `hello` in `[provides] tools` and in the code together.

## Limits

{limits}
- **Not sandboxed:** the host withholds handles, but the process can open files and connect out on
  its own. Only what goes through the host is checked.
- **`--link` follows the folder:** move or delete it and the install breaks; `orrery remove {name}`
  takes the link away, never your files.
"#
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_language_scaffolds_a_manifest_that_loads_and_lists() {
        let root = tempfile::tempdir().expect("a temp dir");
        for lang in LANGS {
            let name = format!("word-count-{lang}");
            let dir = root.path().join(&name);
            let written = scaffold(&dir, &name, lang)
                .unwrap_or_else(|r| panic!("{lang} scaffolds: {}", r.render()));
            assert!(written.iter().any(|p| p.ends_with("README.md")), "{lang}");
            let text = std::fs::read_to_string(dir.join("orrery.toml")).expect("orrery.toml");
            let manifest = orrery_ext_api::ExtensionManifest::from_toml_str(&text, "orrery.toml")
                .unwrap_or_else(|e| panic!("{lang}: {e}\n{text}"));
            assert_eq!(manifest.name.as_str(), name);
            let table: toml::Table = text.parse().expect("toml");
            let problems = orrery_ext_api::manifest::listing_problems(
                table["listing"]["title"].as_str().unwrap_or_default(),
                table["listing"]["description"].as_str().unwrap_or_default(),
            );
            assert!(problems.is_empty(), "{lang}: {problems:?}");
            let readme = std::fs::read_to_string(dir.join("README.md")).expect("README");
            assert!(
                readme.contains("## Limits") && !readme.contains("npm "),
                "{lang}"
            );
        }
        assert!(root.path().join("word-count-rust/src/main.rs").is_file());
        assert!(
            root.path()
                .join("word-count-python/test/test_hello.py")
                .is_file()
        );
        assert!(
            root.path()
                .join("word-count-node/test/hello.test.mjs")
                .is_file()
        );
    }

    #[test]
    fn a_bad_id_an_unknown_language_and_an_existing_folder_are_refused_with_the_fix() {
        let root = tempfile::tempdir().expect("a temp dir");
        let refused = |name: &str, lang: &str| {
            scaffold(&root.path().join(name), name, lang)
                .expect_err(name)
                .render()
        };
        for bad in ["Word", "word_count", "-word", "word-", "a--b", "x", "1st"] {
            assert!(refused(bad, "node").contains("ext new word-count"), "{bad}");
        }
        assert!(refused("orrery-git", "node").contains("ext new git"));
        assert!(refused("hello", "go").contains("--lang node"));
        let dir = root.path().join("hello");
        assert!(scaffold(&dir, "hello", "node").is_ok(), "first time");
        assert!(refused("hello", "node").contains("already exists"));
        assert_eq!(title("word-count"), "Word count");
    }
}

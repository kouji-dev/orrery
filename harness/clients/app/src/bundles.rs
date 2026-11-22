//! The bundles the app runs: the shell, embedded at build time, and each view,
//! compiled from its extension's folder at run time (decisions 0141, 0142).

use std::path::Path;

use nsh_engine::{Bundle, Chunk, Policy};

use crate::compile::{chunk_id, modules, stem};

include!(concat!(env!("OUT_DIR"), "/shell.rs"));

/// What the shell may reach outside its VM: the host's functions and the
/// clipboard (copying from an agent's terminal).
const SHELL_CAPABILITIES: &str = r#"{ "host": ["orrery.*"], "clipboard": true }"#;
/// A view's only capability (decision 0142 §3): the host, whose functions on
/// its channel are `orrery.view` and `orrery.app`.
const VIEW_CAPABILITIES: &str = r#"{ "host": ["orrery.view", "orrery.app"] }"#;

/// `@getorrery/app/ui`: the nsh components, re-exported (decision 0143 §6).
/// A name both modules export would be ambiguous under two `export *`, so
/// each is named once, from `nsh`: in nsh 0.6.1 that is `keymap` alone (the
/// headless test `a_view_imports_every_name_nsh_and_nsh_base_both_export`).
const UI_MODULE: &str =
    "export * from \"nsh\";\nexport * from \"nsh/base\";\nexport { keymap } from \"nsh\";\n";

fn shell_module(rel: &str) -> &'static str {
    SHELL
        .iter()
        .find(|(r, _)| *r == rel)
        .map(|(_, c)| *c)
        .unwrap_or_default()
}

fn policy(json: &str) -> Policy {
    let caps = nsh_engine::parse_capabilities(json).expect("the app's own capabilities parse");
    Policy {
        harden: true,
        declared: Some(caps.clone()),
        granted: Some(caps),
    }
}

/// The shell: `main.tsx` and its modules, `orrery` (decision 0141's native
/// module, here a module over the host channel) among them.
pub fn shell() -> Bundle {
    let mut chunks: Vec<Chunk> = SHELL
        .iter()
        .map(|(rel, code)| Chunk::source(chunk_id(rel), (*code).to_owned()))
        .collect();
    chunks.push(Chunk::source(
        "orrery",
        shell_module("orrery.ts").to_owned(),
    ));
    Bundle::source("import \"main.js\";\n".to_owned())
        .with_chunks(chunks)
        .with_policy(policy(SHELL_CAPABILITIES))
}

/// A view: every module of its folder, `@getorrery/app` (the bridge) and
/// `@getorrery/app/ui`, and an entry that mounts the view's default export
/// (a view that calls `mount` itself exports nothing by default).
///
/// # Errors
///
/// A file that does not compile, or an `entry` that is not in the folder,
/// each with the fix.
pub fn view(dir: &Path, entry: &str) -> Result<Bundle, String> {
    let entry = entry.trim_start_matches("./").replace('\\', "/");
    // Before compiling: a wrong `entry` is said as such, not as another file's error.
    if !dir.join(&entry).is_file() {
        return Err(format!(
            "`{entry}` is not in {}: fix `entry` under [surface] in its orrery.toml",
            dir.display()
        ));
    }
    let sets = [nsh_base::registry().into()];
    let compiled = modules(dir, &sets)?;
    let mut chunks = Vec::new();
    for (rel, code) in compiled {
        chunks.push(Chunk::source(stem(&rel).to_owned(), code.clone()));
        chunks.push(Chunk::source(chunk_id(&rel), code));
    }
    chunks.push(Chunk::source(
        "@getorrery/app",
        shell_module("sdk/app.ts").to_owned(),
    ));
    chunks.push(Chunk::source("@getorrery/app/ui", UI_MODULE.to_owned()));
    let main = format!(
        "import * as view from {:?};\nimport {{ mount }} from \"nsh\";\nif (typeof view.default === \"function\") mount(view.default);\n",
        chunk_id(&entry)
    );
    Ok(Bundle::source(main)
        .with_chunks(chunks)
        .with_policy(policy(VIEW_CAPABILITIES)))
}

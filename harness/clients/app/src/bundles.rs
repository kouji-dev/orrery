//! The bundles the app runs: the shell, embedded at build time, and each view,
//! compiled from its extension's folder at run time (decisions 0141, 0142).

use std::path::Path;

use nsh_engine::{Bundle, Chunk, Policy};

use crate::compile::{chunk_id, modules, stem};

include!(concat!(env!("OUT_DIR"), "/shell.rs"));

/// What the shell may reach outside its VM: the host's functions and the
/// clipboard (copying from an agent's terminal), and the system's notifications in a window (nsh refuses them without).
const SHELL_CAPABILITIES: &str =
    r#"{ "host": ["orrery.*"], "clipboard": true, "notifications": true }"#;
/// A view's only capability (decision 0142 §3): the host, whose functions on
/// its channel are `orrery.view` and `orrery.app`.
const VIEW_CAPABILITIES: &str = r#"{ "host": ["orrery.view", "orrery.app"] }"#;
/// A Rust view's drawing (`ui/tree.tsx`): its calls are to its own instance
/// (`orrery.wasm`) and, from `@getorrery/app/ui`, the app's state for the
/// colour setting (`orrery.app`); the instance's calls go through the host.
const TREE_CAPABILITIES: &str = r#"{ "host": ["orrery.wasm", "orrery.app"] }"#;

/// `@getorrery/app/ui`: Orrery's components over nsh's (decision 0158), the
/// shell's own `ui/sdk/ui.tsx`. It re-exports `nsh` and `nsh/base` and names
/// `keymap`, the one name both export (nsh 0.6.1), once; its own `Button`,
/// `Tabs`, `Tab`, `Toggle` and `Tree` shadow nsh's (the headless test
/// `a_view_imports_every_name_nsh_and_nsh_base_both_export`).
pub fn ui_module() -> &'static str {
    shell_module("sdk/ui.tsx")
}

static DEV_UI: std::sync::OnceLock<std::path::PathBuf> = std::sync::OnceLock::new();

/// `--dev`: the app's own `ui/` folder in a checkout. From then on a view gets `@getorrery/app` and
/// `@getorrery/app/ui` compiled from it when it loads, not the copies built into this binary: a component
/// changed there reaches the views on their next load (Reload, or the window opened again), with no rebuild.
pub fn dev_ui(dir: std::path::PathBuf) {
    let _ = DEV_UI.set(dir);
}

/// The kit's file icons (`sdk/file-icons.ts`: the drawings and the matcher), a module of its own beside the kit.
const FILE_ICONS: &str = "@getorrery/app/file-icons";
/// The kit's text helpers (`sdk/text.ts`), a module of its own beside the kit, as the file icons.
const KIT_TEXT: &str = "@getorrery/app/text";

/// `@getorrery/app`, `@getorrery/app/ui` and the kit's file icons as a view gets them: the checkout's with `--dev`
/// (the built-in ones when it does not compile), else the built-in ones.
fn sdk_modules() -> (String, String, String, String) {
    let built = || {
        (
            shell_module("sdk/app.ts").to_owned(),
            ui_module().to_owned(),
            shell_module("sdk/file-icons.ts").to_owned(),
            shell_module("sdk/text.ts").to_owned(),
        )
    };
    let Some(dir) = DEV_UI.get() else {
        return built();
    };
    let compiled = compiled(dir);
    let Ok(live) = compiled.as_ref() else {
        return built();
    };
    let pick = |rel: &str| live.iter().find(|(r, _)| r == rel).map(|(_, c)| c.clone());
    match (
        pick("sdk/app.ts"),
        pick("sdk/ui.tsx"),
        pick("sdk/file-icons.ts"),
        pick("sdk/text.ts"),
    ) {
        (Some(app), Some(ui), Some(icons), Some(text)) => (app, ui, icons, text),
        _ => built(),
    }
}

/// The shell's modules (path under `ui/`, compiled JS): the desktop client's shell imports them as `app/<path>`.
pub fn shell_modules() -> &'static [(&'static str, &'static str)] {
    SHELL
}

fn shell_module(rel: &str) -> &'static str {
    SHELL
        .iter()
        .find(|(r, _)| *r == rel)
        .map(|(_, c)| *c)
        .unwrap_or_default()
}

/// A bundle's policy from its capabilities (JSON); the desktop client's shell takes the shell's.
pub fn policy(json: &str) -> Policy {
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
    // A Rust view (decision 0157): its block draws the tree its component renders.
    if crate::wasm_views::is_wasm(&entry) {
        return Ok(tree());
    }
    let compiled = compiled(dir);
    let mut chunks = Vec::new();
    for (rel, code) in compiled.as_ref().as_ref().map_err(Clone::clone)? {
        chunks.push(Chunk::source(stem(rel).to_owned(), code.clone()));
        chunks.push(Chunk::source(chunk_id(rel), code.clone()));
    }
    let (sdk, kit, icons, text) = sdk_modules();
    chunks.push(Chunk::source("@getorrery/app", sdk));
    // The kit imports its file icons by a relative path (the shell's layout); a view has them under a name.
    chunks.push(Chunk::source(
        "@getorrery/app/ui",
        kit.replace("\"./file-icons.js\"", &format!("{FILE_ICONS:?}"))
            .replace("\"./text.js\"", &format!("{KIT_TEXT:?}")),
    ));
    chunks.push(Chunk::source(FILE_ICONS, icons));
    chunks.push(Chunk::source(KIT_TEXT, text));
    let main = format!(
        // `rooted`: in a window a view's text takes the window's colour and font, as the shell's.
        "import * as view from {:?};\nimport {{ mount }} from \"nsh\";\nimport {{ rooted }} from \"@getorrery/app/ui\";\nif (typeof view.default === \"function\") mount(rooted(view.default));\n",
        chunk_id(&entry)
    );
    Ok(Bundle::source(main)
        .with_chunks(chunks)
        .with_policy(policy(VIEW_CAPABILITIES)))
}

type Compiled = Result<Vec<(String, String)>, String>;
type Stamp = Vec<(std::path::PathBuf, Option<std::time::SystemTime>, u64)>;

/// Every view folder's modules, compiled once while its files stay as they were (audit 2026-12-17 P5): a pane's
/// second copy, a theme switch and a Reload of an unchanged view compile nothing.
static COMPILED: std::sync::LazyLock<crate::cache::Cache<std::path::PathBuf, Stamp, Compiled>> =
    std::sync::LazyLock::new(|| crate::cache::Cache::new(64));

/// The modules of `dir` ([`modules`]), compiled again only when a file under it was added, removed or saved.
fn compiled(dir: &Path) -> std::sync::Arc<Compiled> {
    COMPILED.get(&dir.to_path_buf(), crate::compile::stamp(dir), || {
        modules(dir, &[nsh_base::registry().into()])
    })
}

/// A pane's copy (decision 0184): as [`view`], and with nsh's web view when its extension's `[requires] web` lists
/// schemes (§9). `http`/`https`: every host (the person types the address); `file` alone: the loopback the host
/// serves files on (`orrery.serveLocal`), which it may then call.
///
/// Limit: nsh 0.6.1 grants web views by host, not by scheme, so `http` or `https` alone opens both.
///
/// # Errors
///
/// As [`view`].
pub fn pane_view(dir: &Path, entry: &str, web: &[String]) -> Result<Bundle, String> {
    let bundle = view(dir, entry)?;
    // A Rust view's block keeps its own capabilities: the web view is JSX's.
    if crate::wasm_views::is_wasm(entry.trim_start_matches("./")) {
        return Ok(bundle);
    }
    Ok(match web_capabilities(web) {
        Some(caps) => bundle.with_policy(policy(&caps)),
        None => bundle,
    })
}

/// The capabilities of a pane copy whose extension lists `web` schemes; `None` for none.
pub fn web_capabilities(web: &[String]) -> Option<String> {
    let has = |s: &str| web.iter().any(|w| w == s);
    let hosts = if has("http") || has("https") {
        r#"["*"]"#
    } else if has("file") {
        r#"["127.0.0.1"]"#
    } else {
        return None;
    };
    let serve = if has("file") {
        r#", "orrery.serveLocal""#
    } else {
        ""
    };
    Some(format!(
        r#"{{ "host": ["orrery.view", "orrery.app"{serve}], "webview": {{ "hosts": {hosts}, "input": true }} }}"#
    ))
}

/// A Rust view's block: `ui/tree.tsx`, which draws the tree the view's
/// component renders and sends the person's input back (`wasm_views`).
pub fn tree() -> Bundle {
    let chunks: Vec<Chunk> = SHELL
        .iter()
        .map(|(rel, code)| Chunk::source(chunk_id(rel), (*code).to_owned()))
        .collect();
    Bundle::source(
        "import { Tree } from \"tree.js\";\nimport { mount } from \"nsh\";\nmount(Tree);\n"
            .to_owned(),
    )
    .with_chunks(chunks)
    .with_policy(policy(TREE_CAPABILITIES))
}

#[cfg(test)]
mod tests {
    use super::{compiled, web_capabilities};

    /// Audit 2026-12-17 P5: each pane copy, each theme switch and each Reload compiled its extension's TSX again.
    #[test]
    fn a_view_folder_is_compiled_once_until_a_file_in_it_changes() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(
            dir.path().join("panel.tsx"),
            "export default function V() { return null; }\n",
        )
        .unwrap();
        let first = compiled(dir.path());
        assert!(first.is_ok(), "{first:?}");
        assert!(
            std::sync::Arc::ptr_eq(&first, &compiled(dir.path())),
            "the same files: not compiled again"
        );
        std::fs::write(dir.path().join("more.ts"), "export const n = 1;\n").unwrap();
        let second = compiled(dir.path());
        assert!(
            !std::sync::Arc::ptr_eq(&first, &second),
            "a file added: compiled again"
        );
        assert_eq!(second.as_ref().as_ref().unwrap().len(), 2);
    }

    fn access(web: &[&str]) -> nsh_engine::Access {
        let web: Vec<String> = web.iter().map(|s| (*s).to_owned()).collect();
        let caps = web_capabilities(&web).expect("a web grant");
        nsh_engine::Access {
            declared: nsh_engine::parse_capabilities(&caps).unwrap(),
            granted: None,
        }
    }

    #[test]
    fn a_pane_gets_a_web_view_only_for_the_schemes_its_extension_lists() {
        assert!(web_capabilities(&[]).is_none());
        let all = access(&["http", "https", "file"]);
        assert!(
            all.allows_webview("https://example.com/")
                && all.allows_webview("http://localhost:3000/")
        );
        assert!(!all.allows_webview("file:///C:/Windows/win.ini"));
        // `file` alone: the loopback the host serves files on, and nothing else.
        let files = access(&["file"]);
        assert!(files.allows_webview("http://127.0.0.1:5000/tok/index.html"));
        assert!(!files.allows_webview("https://example.com/"));
    }
}

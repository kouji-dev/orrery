//! The bundles the app runs: the shell's shared modules, embedded at build time (a debug build compiles them from its
//! checkout), and each view, compiled from its extension's folder at run time (decisions 0141, 0142).

use std::{
    path::{Path, PathBuf},
    sync::{LazyLock, OnceLock},
};

use nsh_engine::{Bundle, Chunk, Policy};

use crate::compile::{chunk_id, modules, stem};

include!(concat!(env!("OUT_DIR"), "/screens.rs"));

/// A view's only capability (decision 0142 §3): the host, whose functions on
/// its channel are `orrery.view` and `orrery.app`.
const VIEW_CAPABILITIES: &str = r#"{ "host": ["orrery.view", "orrery.app"] }"#;
/// A Rust view's drawing (`ui/tree.tsx`): its calls are to its own instance
/// (`orrery.wasm`) and, from `@getorrery/app/ui`, the app's state for the
/// colour setting (`orrery.app`); the instance's calls go through the host.
const TREE_CAPABILITIES: &str = r#"{ "host": ["orrery.wasm", "orrery.app"] }"#;

/// `@getorrery/app/ui`: Orrery's components over nsh's (decision 0158), the
/// shell's own file. It re-exports `nsh` and `nsh/base` and names
/// `keymap`, the one name both export (nsh 0.6.1), once; its own `Button`,
/// `Tabs`, `Tab`, `Toggle` and `Tree` shadow nsh's (the headless test
/// `a_view_imports_every_name_nsh_and_nsh_base_both_export`).
const KIT: &str = "sdk/ui.tsx";

static DEV_UI: OnceLock<PathBuf> = OnceLock::new();

/// `--dev`: the app's own `ui/` folder in a checkout. From then on a view gets `@getorrery/app` and
/// `@getorrery/app/ui` compiled from it when it loads, not the copies built into this binary: a component
/// changed there reaches the views on their next load (Reload, or the window opened again), with no rebuild.
pub fn dev_ui(dir: PathBuf) {
    let _ = DEV_UI.set(dir);
}

/// Screens as built in: (path under `ui/`, compiled JS).
pub type Modules = &'static [(&'static str, &'static str)];

/// How many of the app's screens this program holds inside; a debug build none, unless `ORRERY_EMBED_SCREENS` was set.
pub fn built_in() -> usize {
    SHELL.len()
}

/// The checkout this program reads from: the one `--dev` gave, else the one around the package cargo runs, else around
/// the current folder.
///
/// `built` is the caller's `env!("CARGO_MANIFEST_DIR")`. It is compared, never used: worktrees share one target
/// folder, and cargo takes a program another one built for this one's.
///
/// # Errors
///
/// No checkout there, or not the one that built the program, each with the fix.
pub fn checkout(built: &str) -> Result<PathBuf, String> {
    if let Some(dev) = DEV_UI.get() {
        return find_checkout(std::iter::once(dev.clone()));
    }
    let here = find_checkout(
        std::env::var_os("CARGO_MANIFEST_DIR")
            .map(PathBuf::from)
            .into_iter()
            .chain(std::env::current_dir().ok()),
    )?;
    let from = find_checkout(std::iter::once(PathBuf::from(built)));
    // A worktree that was removed may have stood inside this checkout.
    let same = Path::new(built).is_dir()
        && from.is_ok_and(
            |from| matches!((from.canonicalize(), here.canonicalize()), (Ok(a), Ok(b)) if a == b),
        );
    if !same {
        return Err(format!(
            "this program was built in {built} and runs in {here}: touch harness/clients/app/src/lib.rs, harness/clients/desktop/src/lib.rs and harness/clients/desktop/tests/it.rs in {here}, then build again",
            here = here.display()
        ));
    }
    Ok(here)
}

/// The first of `from`, or folder above it, that is an Orrery checkout.
fn find_checkout(mut from: impl Iterator<Item = PathBuf>) -> Result<PathBuf, String> {
    from.find_map(|dir| {
        dir.ancestors()
            .find(|up| up.join("harness/clients/desktop/ui").is_dir())
            .map(Path::to_path_buf)
    })
    .ok_or_else(|| {
        "this debug build reads its screens from an Orrery checkout and found none: start it in the checkout, or give --dev <checkout>".to_owned()
    })
}

/// `built`, or in a debug build, where nothing is built in, `ui` of the checkout compiled now (`crate_dir`: as
/// [`checkout`]'s `built`). The caller keeps the answer in a static: the text lives as long as the program, as the
/// built-in one does.
///
/// # Errors
///
/// No checkout to read ([`checkout`]), or a file that does not compile, with its path and a code frame.
pub fn screens(built: Modules, crate_dir: &str, ui: &str) -> Result<Modules, String> {
    if !built.is_empty() {
        return Ok(built);
    }
    let compiled = modules(
        &checkout(crate_dir)?.join(ui),
        &[nsh_base::registry().into()],
    )
    .map_err(|e| format!("{ui}/{e}"))?;
    let kept: Modules = compiled
        .into_iter()
        .map(|(rel, code)| -> (&'static str, &'static str) { (rel.leak(), code.leak()) })
        .collect::<Vec<_>>()
        .leak();
    Ok(kept)
}

/// The kit's file icons (`sdk/file-icons.ts`: the drawings and the matcher), a module of its own beside the kit.
const FILE_ICONS: &str = "@getorrery/app/file-icons";
/// The kit's text helpers (`sdk/text.ts`), a module of its own beside the kit, as the file icons.
const KIT_TEXT: &str = "@getorrery/app/text";
/// Where a comment stands in a text (`sdk/places.ts`), a module of its own beside the bridge, which imports it.
const PLACES: &str = "@getorrery/app/places";

/// `@getorrery/app`, `@getorrery/app/ui`, the kit's file icons and text, and the places, as a view gets them: the
/// checkout's with `--dev` (`dev`; the app's own when it does not compile), else the app's own (`built`).
fn sdk_modules(
    dev: Option<&Path>,
    built: Result<Modules, String>,
) -> Result<(String, String, String, String, String), String> {
    let built = || -> Result<_, String> {
        let shell = built?;
        Ok((
            shell_module(shell, "sdk/app.ts"),
            shell_module(shell, KIT),
            shell_module(shell, "sdk/file-icons.ts"),
            shell_module(shell, "sdk/text.ts"),
            shell_module(shell, "sdk/places.ts"),
        ))
    };
    let Some(dir) = dev else {
        return built();
    };
    let compiled = compiled(dir);
    let Ok(live) = compiled.as_ref() else {
        return built();
    };
    let pick = |rel: &str| live.iter().find(|(r, _)| r == rel).map(|(_, c)| c.clone());
    match (
        pick("sdk/app.ts"),
        pick(KIT),
        pick("sdk/file-icons.ts"),
        pick("sdk/text.ts"),
        pick("sdk/places.ts"),
    ) {
        (Some(app), Some(ui), Some(icons), Some(text), Some(places)) => {
            Ok((app, ui, icons, text, places))
        }
        _ => built(),
    }
}

/// The shell's modules: the desktop client's shell imports them as `app/<path>`. Read once per program.
///
/// # Errors
///
/// As [`screens`].
pub fn try_shell_modules() -> Result<Modules, String> {
    static MODULES: LazyLock<Result<Modules, String>> =
        LazyLock::new(|| screens(SHELL, env!("CARGO_MANIFEST_DIR"), "harness/clients/app/ui"));
    MODULES.clone()
}

/// [`try_shell_modules`] for a test, which fails with the reason.
///
/// # Panics
///
/// When it is an error.
pub fn shell_modules() -> Modules {
    try_shell_modules().unwrap_or_else(|why| panic!("{why}"))
}

fn shell_module(shell: Modules, rel: &str) -> String {
    shell
        .iter()
        .find(|(r, _)| *r == rel)
        .map(|(_, c)| (*c).to_owned())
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

/// A view: every module of its folder, `@getorrery/app` (the bridge) and
/// `@getorrery/app/ui`, and an entry that mounts the view's default export
/// (a view that calls `mount` itself exports nothing by default).
///
/// # Errors
///
/// A file that does not compile, or an `entry` that is not in the folder,
/// each with the fix.
pub fn view(dir: &Path, entry: &str) -> Result<Bundle, String> {
    let dev = DEV_UI.get().map(PathBuf::as_path);
    view_over(dir, entry, dev, try_shell_modules())
}

/// [`view`], over the kit of `dev` or of `built` ([`sdk_modules`]).
fn view_over(
    dir: &Path,
    entry: &str,
    dev: Option<&Path>,
    built: Result<Modules, String>,
) -> Result<Bundle, String> {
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
        return built.map(tree);
    }
    let compiled = compiled(dir);
    let mut chunks = Vec::new();
    for (rel, code) in compiled.as_ref().as_ref().map_err(Clone::clone)? {
        chunks.push(Chunk::source(stem(rel).to_owned(), code.clone()));
        chunks.push(Chunk::source(chunk_id(rel), code.clone()));
    }
    let (sdk, kit, icons, text, places) = sdk_modules(dev, built)?;
    // Both import modules of the kit by a relative path (the shell's layout); a view has them under a name.
    chunks.push(Chunk::source(
        "@getorrery/app",
        sdk.replace("\"./places.js\"", &format!("{PLACES:?}")),
    ));
    chunks.push(Chunk::source(
        "@getorrery/app/ui",
        kit.replace("\"./file-icons.js\"", &format!("{FILE_ICONS:?}"))
            .replace("\"./text.js\"", &format!("{KIT_TEXT:?}")),
    ));
    chunks.push(Chunk::source(FILE_ICONS, icons));
    chunks.push(Chunk::source(KIT_TEXT, text));
    chunks.push(Chunk::source(PLACES, places));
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
type Stamp = Vec<(PathBuf, Option<std::time::SystemTime>, u64)>;

/// Every view folder's modules, compiled once while its files stay as they were (audit 2026-12-17 P5): a pane's
/// second copy, a theme switch and a Reload of an unchanged view compile nothing.
static COMPILED: LazyLock<crate::cache::Cache<PathBuf, Stamp, Compiled>> =
    LazyLock::new(|| crate::cache::Cache::new(64));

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
fn tree(shell: Modules) -> Bundle {
    let chunks: Vec<Chunk> = shell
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
    use super::{
        Modules, checkout, compiled, find_checkout, screens, try_shell_modules, view_over,
        web_capabilities,
    };

    #[test]
    fn a_folder_with_no_checkout_above_it_is_refused_with_the_fix() {
        let dir = tempfile::tempdir().unwrap();
        let why = find_checkout(std::iter::once(dir.path().to_path_buf())).unwrap_err();
        assert!(why.contains("give --dev <checkout>"), "{why}");
    }

    #[test]
    fn a_program_built_in_another_checkout_is_refused_with_the_fix() {
        let here = checkout(env!("CARGO_MANIFEST_DIR")).unwrap();
        assert!(here.join("harness/clients/app/ui").is_dir());

        let other = tempfile::tempdir().unwrap();
        for dir in ["app", "desktop/ui"] {
            std::fs::create_dir_all(other.path().join("lane/harness/clients").join(dir)).unwrap();
        }
        for built in [
            other.path().join("lane/harness/clients/app"),
            // A worktree inside this one, removed since.
            here.join("gone/harness/clients/app"),
        ] {
            let why = checkout(built.to_str().unwrap()).unwrap_err();
            assert!(
                why.contains(built.to_str().unwrap())
                    && why.contains("touch harness/clients/app/src/lib.rs"),
                "{why}"
            );
        }
    }

    #[test]
    fn built_in_screens_are_taken_as_they_are() {
        const BUILT: Modules = &[("main.tsx", "export {};")];
        assert_eq!(screens(BUILT, "no/crate", "no/ui"), Ok(BUILT));
    }

    /// `--dev` with a kit that did not compile at the start: the view says why, and the app goes on.
    #[test]
    fn a_view_loaded_while_the_kit_does_not_compile_gives_an_error() {
        let ext = tempfile::tempdir().unwrap();
        std::fs::write(
            ext.path().join("panel.tsx"),
            "export default function V() { return null; }\n",
        )
        .unwrap();
        std::fs::write(ext.path().join("panel.wasm"), "").unwrap();
        let kit = tempfile::tempdir().unwrap();
        std::fs::write(kit.path().join("app.ts"), "export const = ;\n").unwrap();
        assert!(compiled(kit.path()).is_err());

        let why = "harness/clients/app/ui/sdk/app.ts: broken";
        for entry in ["panel.tsx", "panel.wasm"] {
            let view = view_over(ext.path(), entry, Some(kit.path()), Err(why.to_owned()));
            assert_eq!(view.err().as_deref(), Some(why), "{entry}");
        }
        // Broken by a later save: the copy of the start is used.
        assert!(
            view_over(
                ext.path(),
                "panel.tsx",
                Some(kit.path()),
                try_shell_modules()
            )
            .is_ok()
        );
    }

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

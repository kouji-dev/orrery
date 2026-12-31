//! Compiles the desktop shell's TSX (`ui/`) and embeds it, with the app's own
//! compiler step: every file becomes one chunk. In a debug build only with
//! `ORRERY_EMBED_SCREENS`, as the app's `build.rs`.

#[allow(dead_code)]
#[path = "../app/src/compile.rs"]
mod compile;

use std::{fmt::Write as _, path::Path};

fn main() {
    println!("cargo:rerun-if-changed=build.rs");
    println!("cargo:rerun-if-env-changed=ORRERY_EMBED_SCREENS");
    // The window's icon is set at run time; a pinned taskbar button and Explorer read the exe's own.
    #[cfg(windows)]
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("windows") {
        embed_resource::compile("packaging/windows/orrery.rc", embed_resource::NONE)
            .manifest_optional()
            .unwrap_or_else(|e| {
                panic!("the exe's icon does not compile ({e}): install the Windows SDK (rc.exe)")
            });
    }
    let embed = std::env::var("PROFILE").as_deref() == Ok("release")
        || std::env::var_os("ORRERY_EMBED_SCREENS").is_some();
    let mut modules = Vec::new();
    if embed {
        println!("cargo:rerun-if-changed=ui");
        let sets = [nsh_base::registry().into()];
        modules = compile::modules(Path::new("ui"), &sets)
            .unwrap_or_else(|e| panic!("the desktop shell does not compile: ui/{e}"));
        assert!(
            !modules.is_empty(),
            "no screen in ui/: a release would open an empty window"
        );
    }
    let mut out = String::from(
        "/// The desktop shell's modules: (path under `ui/`, compiled JS).\nconst SHELL: &[(&str, &str)] = &[\n",
    );
    for (rel, code) in modules {
        writeln!(out, "    ({rel:?}, {code:?}),").unwrap();
    }
    out.push_str("];\n");
    let dir = std::env::var("OUT_DIR").unwrap();
    // The name an older checkout includes, in the target folder it shares: gone, its build stops instead of
    // keeping screens nobody watches any more.
    let _ = std::fs::remove_file(Path::new(&dir).join("shell.rs"));
    std::fs::write(Path::new(&dir).join("screens.rs"), out).unwrap();
}

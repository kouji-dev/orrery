//! Compiles the shell's TSX (`ui/`) with nsh's JSX compiler and embeds it
//! (decision 0141 §2): every file becomes one chunk (`src/compile.rs`).
//! A debug build embeds nothing and reads `ui/` when it runs (`bundles::screens`),
//! so a saved screen builds nothing; `ORRERY_EMBED_SCREENS` embeds there too.

// The ids are the run time's business; the build only compiles.
#[allow(dead_code)]
#[path = "src/compile.rs"]
mod compile;

use std::{fmt::Write as _, path::Path};

fn main() {
    println!("cargo:rerun-if-changed=build.rs");
    println!("cargo:rerun-if-env-changed=ORRERY_EMBED_SCREENS");
    let embed = std::env::var("PROFILE").as_deref() == Ok("release")
        || std::env::var_os("ORRERY_EMBED_SCREENS").is_some();
    let mut modules = Vec::new();
    if embed {
        println!("cargo:rerun-if-changed=ui");
        let sets = [nsh_base::registry().into()];
        modules = compile::modules(Path::new("ui"), &sets)
            .unwrap_or_else(|e| panic!("the shell does not compile: ui/{e}"));
        assert!(
            !modules.is_empty(),
            "no screen in ui/: a release would open an empty window"
        );
    }
    let mut out = String::from(
        "/// The shell's modules: (path under `ui/`, compiled JS).\nconst SHELL: &[(&str, &str)] = &[\n",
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

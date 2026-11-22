//! Compiles the shell's TSX (`ui/`) with nsh's JSX compiler and embeds it
//! (decision 0141 §2): every file becomes one chunk (`src/compile.rs`).

// The ids are the run time's business; the build only compiles.
#[allow(dead_code)]
#[path = "src/compile.rs"]
mod compile;

use std::{fmt::Write as _, path::Path};

fn main() {
    println!("cargo:rerun-if-changed=ui");
    let sets = [nsh_base::registry().into()];
    let modules = compile::modules(Path::new("ui"), &sets)
        .unwrap_or_else(|e| panic!("the shell does not compile: ui/{e}"));
    let mut out = String::from(
        "/// The shell's modules: (path under `ui/`, compiled JS).\npub const SHELL: &[(&str, &str)] = &[\n",
    );
    for (rel, code) in modules {
        writeln!(out, "    ({rel:?}, {code:?}),").unwrap();
    }
    out.push_str("];\n");
    let dest = Path::new(&std::env::var("OUT_DIR").unwrap()).join("shell.rs");
    std::fs::write(dest, out).unwrap();
}

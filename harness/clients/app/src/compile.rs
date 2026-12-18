//! TSX to the modules QuickJS runs, with nsh's JSX compiler alone (no
//! rolldown): each file of a folder is compiled on its own and becomes a
//! chunk of the bundle, keyed by its path with a `.js` ending. Shared by
//! `build.rs` (the shell, at build time) and the app (views, at run time).
//!
//! shortcut: a relative import resolves only to a file inside the folder,
//! written `./x.js` or `./x`; packages from `node_modules` are not bundled.
//! Upgrade to `nsh_bundler::bundle` (feature `bundle`) when views need npm
//! packages.

use std::path::{Path, PathBuf};

use nsh_core::element::description::SetDescription;

/// Every module under `root`: (path relative to `root` with `/`, compiled JS).
///
/// # Errors
///
/// The first file that does not read or compile, with its path and a code
/// frame.
pub fn modules(root: &Path, sets: &[SetDescription]) -> Result<Vec<(String, String)>, String> {
    let mut files = Vec::new();
    collect(root, &mut files);
    files.sort();
    let mut out = Vec::new();
    for path in files {
        let rel = path
            .strip_prefix(root)
            .unwrap_or(&path)
            .to_string_lossy()
            .replace('\\', "/");
        let source = std::fs::read_to_string(&path)
            .map_err(|e| format!("{rel}: could not be read ({e})"))?;
        let code = nsh_bundler::compile_module(&rel, &primitives_from_home(&source), sets)
            .map_err(|e| format!("{rel}: {e}"))?;
        out.push((rel, code));
    }
    Ok(out)
}

/// What [`modules`] reads under `root`: each module file with its modification time and size, in order. Equal
/// stamps compile to the same modules (the app keeps them by it); an added, removed or saved file moves it.
#[allow(dead_code)] // `build.rs` includes this file and only compiles.
pub fn stamp(root: &Path) -> Vec<(PathBuf, Option<std::time::SystemTime>, u64)> {
    let mut files = Vec::new();
    collect(root, &mut files);
    files.sort();
    files
        .into_iter()
        .map(|p| {
            let meta = std::fs::metadata(&p).ok();
            let at = meta.as_ref().and_then(|m| m.modified().ok());
            let len = meta.map_or(0, |m| m.len());
            (p, at, len)
        })
        .collect()
}

/// nsh's primitives, by their home module: what its compiler makes in place (`nsh_bundler`'s `PRIMITIVES`).
const PRIMITIVES: &[(&str, &[&str])] = &[
    (
        "nsh",
        &[
            "View",
            "Text",
            "Scroll",
            "Overlay",
            "Image",
            "WebView",
            "Video",
            "List",
            "Canvas",
            "Shader",
            "ShaderEffect",
            "ShaderTransition",
            "ScreenEffect",
            "ScreenTransition",
        ],
    ),
    ("nsh/base", &["Input", "Dialog"]),
];

/// Whether `from` is the kit (`@getorrery/app/ui`, or its file inside the app's own UI): it re-exports nsh.
fn is_kit(from: &str) -> bool {
    from == "@getorrery/app/ui" || from.ends_with("sdk/ui.js") || from.ends_with("sdk/ui")
}

/// `source` with every nsh primitive it imports through the kit imported from its home instead.
///
/// nsh's compiler makes a primitive in place only when it is imported from its home module; from anywhere else
/// (the kit re-exports them) it is called as a component, which evaluates its children twice: a node under `d`
/// such levels was made `2^d` times (a dialog of 60 files made 106,822 nodes for the 1,310 it shows). A view keeps
/// importing everything from the kit; this is what the compiler reads. Line numbers are kept.
pub fn primitives_from_home(source: &str) -> String {
    let mut out = String::with_capacity(source.len() + 64);
    let mut rest = source;
    while let Some(at) = rest.find("import") {
        let (before, tail) = rest.split_at(at);
        out.push_str(before);
        // A statement only: `import` first on its line, then `{ names } from "module"`.
        let starts_line = before
            .rsplit('\n')
            .next()
            .is_some_and(|l| l.trim().is_empty());
        let parsed = starts_line.then(|| named_import(tail)).flatten();
        let Some((names, from, len)) = parsed.filter(|(_, from, _)| is_kit(from)) else {
            out.push_str("import");
            rest = &tail["import".len()..];
            continue;
        };
        let mut kept = Vec::new();
        let mut home: Vec<(&str, Vec<&str>)> =
            PRIMITIVES.iter().map(|(m, _)| (*m, Vec::new())).collect();
        for name in names.split(',').map(str::trim).filter(|n| !n.is_empty()) {
            // `View as V` is still `View`; `type X` is a type, never a tag.
            let export = name.split_whitespace().next().unwrap_or(name);
            match PRIMITIVES.iter().position(|(_, all)| all.contains(&export)) {
                Some(i) => home[i].1.push(name),
                None => kept.push(name),
            }
        }
        let mut line = Vec::new();
        if !kept.is_empty() {
            line.push(format!("import {{ {} }} from \"{from}\";", kept.join(", ")));
        }
        for (module, names) in home.into_iter().filter(|(_, n)| !n.is_empty()) {
            line.push(format!(
                "import {{ {} }} from \"{module}\";",
                names.join(", ")
            ));
        }
        out.push_str(&line.join(" "));
        // The statement's own line breaks, so every line after it keeps its number.
        out.push_str(&"\n".repeat(tail[..len].matches('\n').count()));
        rest = &tail[len..];
    }
    out.push_str(rest);
    out
}

/// `import { a, b as c } from "m";` at the start of `s`: its names, its module and its length. `None` for any other
/// form (a default or namespace import, `import type`), which is left as written.
fn named_import(s: &str) -> Option<(&str, &str, usize)> {
    let after = s.strip_prefix("import")?;
    let open = after.find(|c: char| !c.is_whitespace())?;
    if !after[open..].starts_with('{') || open == 0 {
        return None;
    }
    let close = after.find('}')?;
    let names = &after[open + 1..close];
    let tail = after[close + 1..].trim_start();
    let tail = tail.strip_prefix("from")?.trim_start();
    let quote = tail.chars().next().filter(|c| *c == '"' || *c == '\'')?;
    let end = tail[1..].find(quote)?;
    let from = &tail[1..=end];
    let mut len = s.len() - tail.len() + end + 2;
    if s[len..].starts_with(';') {
        len += 1;
    }
    Some((names, from, len))
}

/// `views/panel.tsx` -> `views/panel.js`: the id `./panel.js` resolves to.
pub fn chunk_id(rel: &str) -> String {
    format!("{}.js", stem(rel))
}

/// `views/panel.tsx` -> `views/panel`: the id `./panel` resolves to.
pub fn stem(rel: &str) -> &str {
    rel.rsplit_once('.').map_or(rel, |(stem, _)| stem)
}

fn collect(dir: &Path, out: &mut Vec<PathBuf>) {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        let name = entry.file_name().to_string_lossy().into_owned();
        if path.is_dir() {
            if name != "node_modules" && !name.starts_with('.') {
                collect(&path, out);
            }
        } else if is_module(&name) {
            out.push(path);
        }
    }
}

fn is_module(name: &str) -> bool {
    let module = [".ts", ".tsx", ".js", ".jsx"]
        .iter()
        .any(|e| name.ends_with(e));
    let skipped = name.ends_with(".d.ts") || name.contains(".test.") || name.contains(".spec.");
    module && !skipped
}

#[cfg(test)]
mod tests {
    use super::primitives_from_home as home;

    #[test]
    fn a_primitive_imported_through_the_kit_is_imported_from_its_home() {
        assert_eq!(
            home(
                "import { Button, signal, Text, View as V } from \"@getorrery/app/ui\";\nconst x = 1;\n"
            ),
            "import { Button, signal } from \"@getorrery/app/ui\"; import { Text, View as V } from \"nsh\";\nconst x = 1;\n"
        );
        assert_eq!(
            home("import { Input, Scroll } from '../sdk/ui.js'\n"),
            "import { Scroll } from \"nsh\"; import { Input } from \"nsh/base\";\n",
            "nothing left for the kit, and no semicolon needed"
        );
    }

    #[test]
    fn a_statement_over_several_lines_keeps_the_lines_after_it_where_they_were() {
        let src = "// head\nimport {\n  Button,\n  View,\n} from \"@getorrery/app/ui\";\nexport const at = 6;\n";
        let out = home(src);
        assert_eq!(out.lines().count(), src.lines().count());
        assert_eq!(out.lines().nth(5), Some("export const at = 6;"));
        assert!(out.contains(
            "import { Button } from \"@getorrery/app/ui\"; import { View } from \"nsh\";"
        ));
    }

    #[test]
    fn everything_else_is_left_as_written() {
        for src in [
            "import { View } from \"nsh\";\n",
            "import { agents } from \"@getorrery/app\";\n",
            "import * as ui from \"@getorrery/app/ui\";\n",
            "import type { Tone } from \"@getorrery/app/ui\";\n",
            "const s = 'import { View } from \"@getorrery/app/ui\"';\n",
            "  // import { View } from \"@getorrery/app/ui\";\n",
            "import { Button } from \"@getorrery/app/ui\";\n",
            "import",
        ] {
            let out = home(src);
            // A kit import with no primitive is written again, the same.
            assert_eq!(out, src, "{src}");
        }
    }
}

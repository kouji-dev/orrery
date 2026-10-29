//! Reads the shared design tokens (`ui/styles/tokens.json`, decision 0010 §4)
//! and writes the terminal palette consts into `OUT_DIR/palette.rs`, which
//! `theme.rs` includes. No committed copy of the colours: edit the tokens.

use std::{env, fs, path::PathBuf};

use serde_json::Value;

/// (field, token). `None` is derived: a tinted row on paper, none on graphite.
const FIELDS: &[(&str, Option<&str>)] = &[
    ("bg", Some("term-bg")),
    ("ink", Some("ink")),
    ("ink2", Some("ink-2")),
    ("ink3", Some("ink-3")),
    ("ink4", Some("ink-4")),
    ("ok", Some("sem-add")),
    ("er", Some("sem-del")),
    ("at", Some("sem-attn")),
    ("lv", Some("sem-live")),
    ("ch", Some("sem-change")),
    ("ac", Some("accent-ink")),
    ("panel2", Some("panel-2")),
    ("panel3", Some("panel-3")),
    ("accent", Some("accent")),
    ("fill", Some("accent-fill")),
    ("on", Some("accent-on")),
    ("addBg", None),
    ("addInk", Some("code-add-ink")),
    ("delBg", None),
    ("delInk", Some("code-del-ink")),
    ("stRunning", Some("st-running")),
    ("stBlocked", Some("st-blocked")),
    ("stWaiting", Some("st-waiting")),
    ("stDone", Some("st-done")),
    ("stIdle", Some("st-idle")),
    ("stOffline", Some("st-offline")),
    ("vcsAdded", Some("vcs-added")),
    ("vcsModified", Some("vcs-modified")),
    ("vcsDeleted", Some("vcs-deleted")),
    ("vcsConflicted", Some("vcs-conflicted")),
    ("vcsUntracked", Some("vcs-untracked")),
    ("vcsIgnored", Some("vcs-ignored")),
    ("synKw", Some("syn-kw")),
    ("synStr", Some("syn-str")),
    ("synNum", Some("syn-num")),
    ("synCom", Some("syn-com")),
    ("synType", Some("syn-type")),
    ("synFn", Some("ink")),
    ("synPunc", Some("ink-2")),
    ("termBody", Some("term-body")),
];

fn snake(s: &str) -> String {
    let mut out = String::new();
    for c in s.chars() {
        if c.is_ascii_uppercase() {
            out.push('_');
            out.push(c.to_ascii_lowercase());
        } else {
            out.push(c);
        }
    }
    out
}

fn hex(theme: &Value, token: &str) -> u32 {
    let v = theme[token]
        .as_str()
        .unwrap_or_else(|| panic!("ui/styles/tokens.json: token `{token}` is missing"));
    if v.len() != 7 || !v.starts_with('#') {
        panic!("ui/styles/tokens.json: token `{token}` is not #rrggbb: {v}");
    }
    u32::from_str_radix(&v[1..], 16).unwrap_or_else(|_| panic!("token `{token}` is not hex: {v}"))
}

/// Blend `c` over `bg` at alpha `a`, per channel.
fn mix(c: u32, bg: u32, a: f64) -> u32 {
    let mut out = 0;
    for s in [16u32, 8, 0] {
        let x = ((c >> s) & 255) as f64;
        let y = ((bg >> s) & 255) as f64;
        out |= ((y + (x - y) * a).round() as u32 & 255) << s;
    }
    out
}

fn render(tokens: &Value, key: &str, name: &str) -> String {
    let t = &tokens[key];
    let tinted = key == "paper";
    let bg = hex(t, "term-bg");
    let mut s = format!("/// The {key} palette.\npub const {name}: Rgb = Rgb {{\n");
    for (field, token) in FIELDS {
        let v = match (token, *field) {
            (Some(tok), _) => hex(t, tok),
            (None, "addBg") if tinted => mix(hex(t, "sem-add"), bg, 0.1),
            (None, "delBg") if tinted => mix(hex(t, "sem-del"), bg, 0.18),
            (None, _) => 0,
        };
        s.push_str(&format!("    {}: 0x{v:06x},\n", snake(field)));
    }
    s.push_str("};\n");
    s
}

fn main() {
    let manifest = PathBuf::from(env::var("CARGO_MANIFEST_DIR").expect("CARGO_MANIFEST_DIR"));
    let src = manifest.join("../../../ui/styles/tokens.json");
    println!("cargo:rerun-if-changed={}", src.display());
    println!("cargo:rerun-if-changed=build.rs");
    let text = fs::read_to_string(&src)
        .unwrap_or_else(|e| panic!("cannot read {}: {e}", src.display()));
    let tokens: Value = serde_json::from_str(&text).expect("ui/styles/tokens.json is not JSON");
    let out = format!(
        "{}\n{}",
        render(&tokens, "graphite", "GRAPHITE"),
        render(&tokens, "paper", "PAPER")
    );
    let dest = PathBuf::from(env::var("OUT_DIR").expect("OUT_DIR")).join("palette.rs");
    fs::write(dest, out).expect("write palette.rs");
}

//! Syntax colours for a fenced code block, one line at a time.
//!
//! A tokenizer, not a parser: keywords, strings, comments and numbers, by a
//! table per language. Each line starts from a small carried [`State`] (inside
//! a block comment, inside a string still open), so a streaming answer is
//! coloured as it arrives and never needs the whole block. The same table and
//! the same cases (`harness/clients/conformance/highlight.json`) are in
//! `cells-ts/src/el/highlight.ts`.

use crate::{Line, Seg, t};

/// What a run of code is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Kind {
    Plain,
    Keyword,
    Str,
    Comment,
    Number,
}

impl Kind {
    // Mono has no hue: weight and faintness carry what the colour would.
    fn cls(self, m: bool) -> &'static str {
        match (self, m) {
            (Kind::Plain, _) | (Kind::Str | Kind::Number, true) => "i",
            (Kind::Keyword, false) => "ck",
            (Kind::Keyword, true) => "b",
            (Kind::Str, false) => "cs",
            (Kind::Comment, false) => "cc",
            (Kind::Comment, true) => "d it",
            (Kind::Number, false) => "cn",
        }
    }
}

/// Where a line starts: inside a block comment or a string the line before left open.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct State(Option<(Kind, String, bool)>);

/// A string form: opener, closer, whether it runs on past the line's end, whether `\` escapes.
type Str = (&'static str, &'static str, bool, bool);

struct Lang {
    keywords: &'static [&'static str],
    line: &'static [&'static str],
    block: Option<(&'static str, &'static str)>,
    strings: &'static [Str],
    /// Rust's raw strings (`r#"…"#`) and char literals (`'x'`, never a lifetime).
    rust: bool,
}

const DQ: Str = ("\"", "\"", false, true);
const SQ: Str = ("'", "'", false, true);
const C: Option<(&str, &str)> = Some(("/*", "*/"));

static RUST: Lang = Lang {
    keywords: &[
        "as", "async", "await", "break", "const", "continue", "crate", "dyn", "else", "enum",
        "extern", "false", "fn", "for", "if", "impl", "in", "let", "loop", "match", "mod", "move",
        "mut", "pub", "ref", "return", "self", "Self", "static", "struct", "super", "trait",
        "true", "type", "unsafe", "use", "where", "while",
    ],
    line: &["//"],
    block: C,
    strings: &[("\"", "\"", true, true)],
    rust: true,
};

static JS: Lang = Lang {
    keywords: &[
        "abstract",
        "as",
        "async",
        "await",
        "break",
        "case",
        "catch",
        "class",
        "const",
        "continue",
        "debugger",
        "default",
        "delete",
        "do",
        "else",
        "enum",
        "export",
        "extends",
        "false",
        "finally",
        "for",
        "from",
        "function",
        "if",
        "implements",
        "import",
        "in",
        "instanceof",
        "interface",
        "let",
        "new",
        "null",
        "of",
        "private",
        "protected",
        "public",
        "readonly",
        "return",
        "static",
        "super",
        "switch",
        "this",
        "throw",
        "true",
        "try",
        "type",
        "typeof",
        "undefined",
        "var",
        "void",
        "while",
        "yield",
    ],
    line: &["//"],
    block: C,
    strings: &[DQ, SQ, ("`", "`", true, true)],
    rust: false,
};

static PY: Lang = Lang {
    keywords: &[
        "False", "None", "True", "and", "as", "assert", "async", "await", "break", "class",
        "continue", "def", "del", "elif", "else", "except", "finally", "for", "from", "global",
        "if", "import", "in", "is", "lambda", "nonlocal", "not", "or", "pass", "raise", "return",
        "try", "while", "with", "yield",
    ],
    line: &["#"],
    block: None,
    strings: &[
        ("\"\"\"", "\"\"\"", true, true),
        ("'''", "'''", true, true),
        DQ,
        SQ,
    ],
    rust: false,
};

static GO: Lang = Lang {
    keywords: &[
        "break",
        "case",
        "chan",
        "const",
        "continue",
        "default",
        "defer",
        "else",
        "fallthrough",
        "false",
        "for",
        "func",
        "go",
        "goto",
        "if",
        "import",
        "interface",
        "map",
        "nil",
        "package",
        "range",
        "return",
        "select",
        "struct",
        "switch",
        "true",
        "type",
        "var",
    ],
    line: &["//"],
    block: C,
    strings: &[DQ, ("`", "`", true, false)],
    rust: false,
};

static JSON: Lang = Lang {
    keywords: &["true", "false", "null"],
    line: &[],
    block: None,
    strings: &[DQ],
    rust: false,
};

static TOML: Lang = Lang {
    keywords: &["true", "false"],
    line: &["#"],
    block: None,
    strings: &[
        ("\"\"\"", "\"\"\"", true, true),
        ("'''", "'''", true, false),
        DQ,
        ("'", "'", false, false),
    ],
    rust: false,
};

static YAML: Lang = Lang {
    keywords: &["true", "false", "null", "yes", "no"],
    line: &["#"],
    block: None,
    strings: &[DQ, ("'", "'", false, false)],
    rust: false,
};

static BASH: Lang = Lang {
    keywords: &[
        "if", "then", "else", "elif", "fi", "for", "while", "until", "do", "done", "case", "esac",
        "function", "in", "return", "local", "export", "break", "continue",
    ],
    line: &["#"],
    block: None,
    strings: &[DQ, ("'", "'", false, false)],
    rust: false,
};

static HTML: Lang = Lang {
    keywords: &[],
    line: &[],
    block: Some(("<!--", "-->")),
    // Only `"`: an apostrophe in prose is not a string.
    strings: &[("\"", "\"", false, false)],
    rust: false,
};

static CSS: Lang = Lang {
    keywords: &[],
    line: &[],
    block: C,
    strings: &[DQ, SQ],
    rust: false,
};

/// The fence tag's first word, lowercased: `rust,ignore` and `ts title=x` are `rust` and `ts`.
fn name(tag: &str) -> String {
    tag.split(|c: char| c.is_whitespace() || c == ',' || c == '{')
        .next()
        .unwrap_or("")
        .to_ascii_lowercase()
}

fn lang(name: &str) -> Option<&'static Lang> {
    Some(match name {
        "rust" | "rs" => &RUST,
        "typescript" | "ts" | "tsx" | "javascript" | "js" | "jsx" | "mjs" | "cjs" => &JS,
        "python" | "py" => &PY,
        "go" | "golang" => &GO,
        "json" => &JSON,
        "toml" => &TOML,
        "yaml" | "yml" => &YAML,
        "bash" | "sh" | "shell" | "zsh" => &BASH,
        "html" | "htm" | "xml" | "svg" => &HTML,
        "css" => &CSS,
        _ => return None,
    })
}

/// Where `close` ends, scanning from byte `from` (`\` skips a byte when `esc`); the line's end if it never does.
fn close_at(b: &[u8], from: usize, close: &str, esc: bool) -> (usize, bool) {
    let mut j = from;
    while j < b.len() {
        if esc && b[j] == b'\\' {
            j += 2;
            continue;
        }
        if b[j..].starts_with(close.as_bytes()) {
            return (j + close.len(), true);
        }
        j += 1;
    }
    (b.len(), false)
}

/// A Rust char literal at the start of `r` (`'x'`, `'\n'`, `'\u{41}'`): its length; `None` for a lifetime.
fn char_lit(r: &str) -> Option<usize> {
    if r.as_bytes().get(1) == Some(&b'\\') {
        return r.get(3..)?.find('\'').map(|e| e + 4);
    }
    let w = r[1..].chars().next()?.len_utf8();
    (r.as_bytes().get(1 + w) == Some(&b'\'')).then_some(w + 2)
}

fn word(c: u8) -> bool {
    c.is_ascii_alphanumeric() || c == b'_'
}

/// One line of a fence tagged `tag`, from `state`: its runs, and the state the next line starts in.
/// An unknown tag is today's single run, unchanged.
#[must_use]
pub fn highlight(tag: &str, line: &str, state: &State, m: bool) -> (Line, State) {
    let name = name(tag);
    if name == "diff" || name == "patch" {
        // The diff element's own classes; the sign itself stays, so no colour is the only signal.
        let c = if line.starts_with("@@") {
            "ch"
        } else if line.starts_with('+') {
            "addb"
        } else if line.starts_with('-') {
            "delb"
        } else {
            "i"
        };
        return (vec![t(line, c)], State::default());
    }
    let Some(l) = lang(&name) else {
        return (vec![t(line, "i")], State::default());
    };
    let b = line.as_bytes();
    let n = b.len();
    let mut o: Line = Vec::new();
    let mut put = |a: usize, z: usize, k: Kind| {
        if z <= a {
            return;
        }
        let c = k.cls(m);
        if let Some(Seg::T(x, lc)) = o.last_mut()
            && *lc == c
        {
            x.push_str(&line[a..z]);
        } else {
            o.push(t(&line[a..z], c));
        }
    };
    let mut st = State::default();
    let mut i = 0;
    if let Some((k, close, esc)) = &state.0 {
        let (end, closed) = close_at(b, 0, close, *esc);
        put(0, end, *k);
        i = end;
        if !closed {
            st = state.clone();
        }
    }
    while i < n {
        let r = &b[i..];
        let c = b[i];
        // `#` opens a comment only at the start or after a space: `$#`, `a#b` stay as written.
        if l.line.iter().any(|mk| {
            r.starts_with(mk.as_bytes()) && (*mk != "#" || i == 0 || b[i - 1].is_ascii_whitespace())
        }) {
            put(i, n, Kind::Comment);
            break;
        }
        if let Some((open, close)) = l.block
            && r.starts_with(open.as_bytes())
        {
            let (end, closed) = close_at(b, i + open.len(), close, false);
            put(i, end, Kind::Comment);
            if !closed {
                st = State(Some((Kind::Comment, close.to_owned(), false)));
            }
            i = end;
            continue;
        }
        if l.rust {
            let p = if r.starts_with(b"br") {
                2
            } else {
                usize::from(c == b'r')
            };
            let hashes = r[p..].iter().take_while(|x| **x == b'#').count();
            if p > 0 && r.get(p + hashes) == Some(&b'"') {
                let close = format!("\"{}", "#".repeat(hashes));
                let (end, closed) = close_at(b, i + p + hashes + 1, &close, false);
                put(i, end, Kind::Str);
                if !closed {
                    st = State(Some((Kind::Str, close, false)));
                }
                i = end;
                continue;
            }
            if c == b'\''
                && let Some(len) = char_lit(&line[i..])
            {
                put(i, i + len, Kind::Str);
                i += len;
                continue;
            }
        }
        if let Some(&(open, close, multi, esc)) =
            l.strings.iter().find(|s| r.starts_with(s.0.as_bytes()))
        {
            let (end, closed) = close_at(b, i + open.len(), close, esc);
            put(i, end, Kind::Str);
            if !closed && multi {
                st = State(Some((Kind::Str, close.to_owned(), esc)));
            }
            i = end;
            continue;
        }
        if c.is_ascii_alphabetic() || c == b'_' {
            let len = r.iter().take_while(|x| word(**x)).count();
            let k = if l.keywords.contains(&&line[i..i + len]) {
                Kind::Keyword
            } else {
                Kind::Plain
            };
            put(i, i + len, k);
            i += len;
            continue;
        }
        if c.is_ascii_digit() {
            let mut j = i;
            while j < n
                && (word(b[j]) || (b[j] == b'.' && b.get(j + 1).is_some_and(u8::is_ascii_digit)))
            {
                j += 1;
            }
            put(i, j, Kind::Number);
            i = j;
            continue;
        }
        let w = line[i..].chars().next().map_or(1, char::len_utf8);
        put(i, i + w, Kind::Plain);
        i += w;
    }
    if o.is_empty() {
        o.push(t("", "i"));
    }
    (o, st)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The cases `cells-ts/test/highlight.test.ts` runs too, line by line with the state carried.
    #[test]
    fn the_shared_cases_colour_the_same_runs() {
        let p = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("../conformance/highlight.json");
        let s = std::fs::read_to_string(&p).unwrap_or_else(|e| panic!("{}: {e}", p.display()));
        let v: serde_json::Value = serde_json::from_str(&s).expect("the fixture is JSON");
        for case in v["cases"].as_array().expect("cases") {
            let tag = case["lang"].as_str().expect("lang");
            let m = case["mono"].as_bool().unwrap_or(false);
            let lines = case["lines"].as_array().expect("lines");
            let want = case["want"].as_array().expect("want");
            assert_eq!(lines.len(), want.len(), "{}", case["name"]);
            let mut st = State::default();
            for (line, want) in lines.iter().zip(want) {
                let line = line.as_str().expect("a line");
                let (got, next) = highlight(tag, line, &st, m);
                st = next;
                let got: Vec<(String, String)> = got
                    .into_iter()
                    .filter_map(|s| match s {
                        Seg::T(x, c) => Some((x, c)),
                        _ => None,
                    })
                    .collect();
                let want: Vec<(String, String)> =
                    serde_json::from_value(want.clone()).expect("runs");
                assert_eq!(got, want, "{} · {line:?}", case["name"]);
            }
        }
    }

    /// A line of plain text is one run, as before highlighting.
    #[test]
    fn a_line_with_nothing_to_colour_is_one_run() {
        let (l, _) = highlight("rust", "a + b - c", &State::default(), false);
        assert_eq!(l, vec![t("a + b - c", "i")]);
    }
}

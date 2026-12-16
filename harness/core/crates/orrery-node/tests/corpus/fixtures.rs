//! A recorded session: `fixtures/<name>.bin` (the program's output, byte for byte) and `fixtures/<name>.json`
//! (its size, the resizes at their byte offsets, how it was recorded). Written by `record.rs`.

use std::path::Path;

pub struct Fixture {
    pub name: String,
    pub bytes: Vec<u8>,
    pub cols: u16,
    pub rows: u16,
    /// `(offset, cols, rows)`: the resize happens after `bytes[..offset]`.
    pub resizes: Vec<(usize, u16, u16)>,
}

/// Every fixture, by name.
pub fn all() -> Vec<Fixture> {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/corpus/fixtures");
    let mut names: Vec<String> = std::fs::read_dir(&dir)
        .expect("tests/corpus/fixtures")
        .filter_map(|e| {
            e.ok()?
                .file_name()
                .to_str()?
                .strip_suffix(".bin")
                .map(str::to_owned)
        })
        .collect();
    names.sort();
    names
        .into_iter()
        .map(|name| {
            let side: serde_json::Value = serde_json::from_str(
                &std::fs::read_to_string(dir.join(format!("{name}.json")))
                    .unwrap_or_else(|e| panic!("{name}.json: {e}")),
            )
            .unwrap_or_else(|e| panic!("{name}.json: {e}"));
            let n = |v: &serde_json::Value| {
                v.as_u64()
                    .unwrap_or_else(|| panic!("{name}.json: a number expected"))
                    as u16
            };
            Fixture {
                bytes: std::fs::read(dir.join(format!("{name}.bin"))).expect("fixture bytes"),
                cols: n(&side["cols"]),
                rows: n(&side["rows"]),
                resizes: side["resizes"]
                    .as_array()
                    .into_iter()
                    .flatten()
                    .map(|r| {
                        (
                            r["at"].as_u64().expect("resize `at`") as usize,
                            n(&r["cols"]),
                            n(&r["rows"]),
                        )
                    })
                    .collect(),
                name,
            }
        })
        .collect()
}

/// Something fed the fixture's bytes and its resizes.
pub trait Target {
    fn feed(&mut self, bytes: &[u8]);
    fn resize(&mut self, cols: u16, rows: u16);
}

impl Fixture {
    /// Feed `bytes[from..to]` to `t`, applying the resizes recorded in that range at their offsets (one at the
    /// very end is applied by the range that ends there).
    pub fn play(&self, t: &mut dyn Target, from: usize, to: usize) {
        let end = self.bytes.len();
        let mut at = from;
        for &(off, c, r) in &self.resizes {
            if off >= from && (off < to || (to == end && off == end)) {
                t.feed(&self.bytes[at..off]);
                t.resize(c, r);
                at = off;
            }
        }
        t.feed(&self.bytes[at..to]);
    }

    /// Whether a cut at `k` would split a UTF-8 character.
    pub fn inside_char(&self, k: usize) -> bool {
        self.bytes.get(k).is_some_and(|b| b & 0xc0 == 0x80)
            && self.bytes[..k].iter().rev().take(3).any(|b| *b >= 0xc2)
    }

    /// The offsets (`1..len`) where a parser is at rest: not inside an escape sequence or a UTF-8 character.
    pub fn at_rest(&self) -> Vec<usize> {
        #[derive(Clone, Copy, PartialEq)]
        enum S {
            Ground,
            Esc,
            EscInter,
            Csi,
            Str,
            StrEsc,
            Utf8(u8),
        }
        fn esc(b: u8) -> S {
            match b {
                b'[' => S::Csi,
                b']' | b'P' | b'X' | b'^' | b'_' => S::Str,
                0x20..=0x2f => S::EscInter,
                _ => S::Ground,
            }
        }
        let mut s = S::Ground;
        let mut out = Vec::new();
        for (i, &b) in self.bytes.iter().enumerate() {
            s = match s {
                S::Ground | S::Utf8(_) if b == 0x1b => S::Esc,
                S::Utf8(n) if (0x80..0xc0).contains(&b) => {
                    if n > 1 {
                        S::Utf8(n - 1)
                    } else {
                        S::Ground
                    }
                }
                S::Ground | S::Utf8(_) => match b {
                    0xc0..=0xdf => S::Utf8(1),
                    0xe0..=0xef => S::Utf8(2),
                    0xf0..=0xf7 => S::Utf8(3),
                    _ => S::Ground,
                },
                S::Esc => esc(b),
                S::EscInter => {
                    if (0x20..0x30).contains(&b) {
                        S::EscInter
                    } else {
                        S::Ground
                    }
                }
                S::Csi => {
                    if (0x40..0x7f).contains(&b) {
                        S::Ground
                    } else if b == 0x1b {
                        S::Esc
                    } else {
                        S::Csi
                    }
                }
                S::Str => match b {
                    0x07 => S::Ground,
                    0x1b => S::StrEsc,
                    _ => S::Str,
                },
                S::StrEsc => {
                    if b == b'\\' {
                        S::Ground
                    } else {
                        esc(b)
                    }
                }
            };
            if s == S::Ground && i + 1 < self.bytes.len() {
                out.push(i + 1);
            }
        }
        out
    }
}

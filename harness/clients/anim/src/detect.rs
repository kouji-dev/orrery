//! What the terminal can show: asked once at startup, never assumed.
//!
//! The parsers are pure. [`probe`] writes the queries and reads replies with a
//! deadline on whatever reader/writer it is handed.

use std::io::{self, Write};
use std::time::{Duration, Instant};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Protocol {
    Kitty,
    Iterm2,
    Sixel,
}

/// Image id used in the Kitty support query.
const QUERY_ID: u32 = 31;
/// Cell size when the terminal does not say.
pub const DEFAULT_CELL: (u16, u16) = (8, 16);
/// How long to wait for the terminal. DA1 is answered by every terminal worth
/// drawing in, so the wait ends at its reply; this is only the ceiling.
pub const PROBE_TIMEOUT: Duration = Duration::from_millis(200);

/// What the queries came back with.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Replies {
    pub kitty: bool,
    /// Attributes of the DA1 reply, `None` if it never came.
    pub da1: Option<Vec<u32>>,
    /// Cell (width, height) in pixels, from `CSI 16 t`.
    pub cell_px: Option<(u16, u16)>,
    /// Text area (width, height) in pixels, from `CSI 14 t`.
    pub window_px: Option<(u32, u32)>,
    /// XTVERSION text, e.g. `iTerm2 3.5.0`.
    pub xtversion: Option<String>,
}

impl Replies {
    pub fn sixel(&self) -> bool {
        self.da1.as_ref().is_some_and(|a| a.contains(&4))
    }
}

/// Parse everything recognisable in `buf`; unknown bytes are skipped.
pub fn parse_replies(buf: &[u8]) -> Replies {
    let mut r = Replies::default();
    let mut i = 0;
    while i < buf.len() {
        if buf[i] != 0x1b || i + 1 >= buf.len() {
            i += 1;
            continue;
        }
        match buf[i + 1] {
            b'_' | b'P' => {
                let body_start = i + 2;
                let (end, next) = find_st(buf, body_start);
                let body = String::from_utf8_lossy(&buf[body_start..end]);
                if buf[i + 1] == b'_' {
                    if let Some(g) = body.strip_prefix('G') {
                        if g.contains(&format!("i={QUERY_ID}")) {
                            r.kitty = true;
                        }
                    }
                } else if let Some(v) = body.strip_prefix(">|") {
                    r.xtversion = Some(v.trim().to_string());
                }
                i = next;
            }
            b'[' => {
                let start = i + 2;
                let mut j = start;
                while j < buf.len() && !(0x40..=0x7e).contains(&buf[j]) {
                    j += 1;
                }
                if j >= buf.len() {
                    break;
                }
                let params = String::from_utf8_lossy(&buf[start..j]).into_owned();
                let nums =
                    |s: &str| -> Vec<u32> { s.split(';').filter_map(|n| n.parse().ok()).collect() };
                match buf[j] {
                    b'c' if params.starts_with('?') => r.da1 = Some(nums(&params[1..])),
                    b't' => {
                        let n = nums(&params);
                        match n.as_slice() {
                            [6, h, w] if *w > 0 && *h > 0 => {
                                r.cell_px = Some((*w as u16, *h as u16))
                            }
                            [4, h, w] if *w > 0 && *h > 0 => r.window_px = Some((*w, *h)),
                            _ => {}
                        }
                    }
                    _ => {}
                }
                i = j + 1;
            }
            _ => i += 2,
        }
    }
    r
}

/// End of a string terminated by `ESC \` or BEL: (end of body, index after).
fn find_st(buf: &[u8], from: usize) -> (usize, usize) {
    let mut j = from;
    while j < buf.len() {
        if buf[j] == 0x07 {
            return (j, j + 1);
        }
        if buf[j] == 0x1b && buf.get(j + 1) == Some(&b'\\') {
            return (j, j + 2);
        }
        j += 1;
    }
    (buf.len(), buf.len())
}

/// The terminal's answer, settled.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Caps {
    pub protocol: Option<Protocol>,
    /// Cell (width, height) in pixels.
    pub cell_px: (u16, u16),
}

fn parse_override(v: &str) -> Option<Option<Protocol>> {
    match v.trim().to_ascii_lowercase().as_str() {
        "kitty" => Some(Some(Protocol::Kitty)),
        "iterm2" | "iterm" => Some(Some(Protocol::Iterm2)),
        "sixel" => Some(Some(Protocol::Sixel)),
        "none" | "off" | "0" => Some(None),
        _ => None,
    }
}

/// Settle `replies` and the environment into [`Caps`]. `grid` is the terminal
/// size in cells, used to turn a window pixel size into a cell size.
/// `ORRERY_GRAPHICS` wins over everything; the order otherwise is Kitty,
/// iTerm2, Sixel.
pub fn resolve(env: &dyn Fn(&str) -> Option<String>, replies: &Replies, grid: (u16, u16)) -> Caps {
    let cell_px = replies
        .cell_px
        .or_else(|| match (replies.window_px, grid) {
            (Some((w, h)), (c, r)) if c > 0 && r > 0 => {
                let cell = ((w / c as u32) as u16, (h / r as u32) as u16);
                (cell.0 > 0 && cell.1 > 0).then_some(cell)
            }
            _ => None,
        })
        .unwrap_or(DEFAULT_CELL);
    if let Some(forced) = env("ORRERY_GRAPHICS").and_then(|v| parse_override(&v)) {
        return Caps {
            protocol: forced,
            cell_px,
        };
    }
    let iterm = env("TERM_PROGRAM").is_some_and(|t| t.contains("iTerm"))
        || replies
            .xtversion
            .as_deref()
            .is_some_and(|v| v.contains("iTerm2"));
    let protocol = if replies.kitty {
        Some(Protocol::Kitty)
    } else if iterm {
        Some(Protocol::Iterm2)
    } else if replies.sixel() {
        Some(Protocol::Sixel)
    } else {
        None
    };
    Caps { protocol, cell_px }
}

/// The bytes that ask: Kitty support, cell size, text-area size, XTVERSION,
/// and DA1 last (terminals answer in order, so DA1 means "that was all").
pub fn queries() -> Vec<u8> {
    format!("\x1b_Gi={QUERY_ID},s=1,v=1,a=q,t=d,f=24;AAAA\x1b\\\x1b[16t\x1b[14t\x1b[>q\x1b[c")
        .into_bytes()
}

/// A source of terminal replies that can give up: a raw-mode stdin with a
/// poll, a ConPTY pipe, or a canned buffer in a test. `Ok(0)` means nothing
/// arrived within `timeout`.
pub trait ReplySource {
    fn read_timeout(&mut self, buf: &mut [u8], timeout: Duration) -> io::Result<usize>;
}

/// Ask the terminal and settle the answer. Never blocks past
/// [`PROBE_TIMEOUT`]; a silent terminal gives no protocol. With
/// `ORRERY_GRAPHICS=none` nothing is written at all.
pub fn probe<W: Write, R: ReplySource>(
    out: &mut W,
    input: &mut R,
    env: &dyn Fn(&str) -> Option<String>,
    grid: (u16, u16),
) -> io::Result<Caps> {
    if env("ORRERY_GRAPHICS").and_then(|v| parse_override(&v)) == Some(None) {
        return Ok(Caps {
            protocol: None,
            cell_px: DEFAULT_CELL,
        });
    }
    out.write_all(&queries())?;
    out.flush()?;
    let deadline = Instant::now() + PROBE_TIMEOUT;
    let mut got = Vec::new();
    let mut chunk = [0u8; 512];
    loop {
        let left = deadline.saturating_duration_since(Instant::now());
        if left.is_zero() {
            break;
        }
        let n = input.read_timeout(&mut chunk, left)?;
        if n == 0 {
            break;
        }
        got.extend_from_slice(&chunk[..n]);
        if parse_replies(&got).da1.is_some() {
            break;
        }
    }
    Ok(resolve(env, &parse_replies(&got), grid))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::VecDeque;

    fn no_env(_: &str) -> Option<String> {
        None
    }

    fn env_of(pairs: &'static [(&'static str, &'static str)]) -> impl Fn(&str) -> Option<String> {
        move |k| {
            pairs
                .iter()
                .find(|(n, _)| *n == k)
                .map(|(_, v)| v.to_string())
        }
    }

    #[test]
    fn kitty_reply_ok_and_error_both_mean_supported() {
        assert!(parse_replies(b"\x1b_Gi=31;OK\x1b\\").kitty);
        assert!(parse_replies(b"\x1b_Gi=31;ENOTSUPPORTED:x\x1b\\").kitty);
        assert!(!parse_replies(b"\x1b_Gi=99;OK\x1b\\").kitty);
        assert!(!parse_replies(b"\x1b[?62;c").kitty);
    }

    #[test]
    fn da1_sixel_bit() {
        let r = parse_replies(b"\x1b[?62;4;6;22c");
        assert_eq!(r.da1, Some(vec![62, 4, 6, 22]));
        assert!(r.sixel());
        assert!(!parse_replies(b"\x1b[?62;22c").sixel());
        assert!(!parse_replies(b"").sixel());
    }

    #[test]
    fn cell_size_replies() {
        assert_eq!(parse_replies(b"\x1b[6;20;10t").cell_px, Some((10, 20)));
        assert_eq!(
            parse_replies(b"\x1b[4;800;1200t").window_px,
            Some((1200, 800))
        );
        assert_eq!(parse_replies(b"\x1b[6;0;0t").cell_px, None);
    }

    #[test]
    fn xtversion_names_iterm2() {
        let r = parse_replies(b"\x1bP>|iTerm2 3.5.0\x1b\\");
        assert_eq!(r.xtversion.as_deref(), Some("iTerm2 3.5.0"));
        assert_eq!(
            resolve(&no_env, &r, (80, 24)).protocol,
            Some(Protocol::Iterm2)
        );
    }

    #[test]
    fn replies_in_one_buffer_with_noise() {
        let r = parse_replies(b"xx\x1b_Gi=31;OK\x1b\\\x1b[6;16;8t\x1b[?64;4c");
        assert!(r.kitty && r.sixel());
        assert_eq!(r.cell_px, Some((8, 16)));
    }

    #[test]
    fn resolve_order_and_cell_fallbacks() {
        let kitty_and_sixel = parse_replies(b"\x1b_Gi=31;OK\x1b\\\x1b[?4c");
        assert_eq!(
            resolve(&no_env, &kitty_and_sixel, (80, 24)).protocol,
            Some(Protocol::Kitty)
        );
        let sixel = parse_replies(b"\x1b[?4c");
        let caps = resolve(&no_env, &sixel, (80, 24));
        assert_eq!(
            (caps.protocol, caps.cell_px),
            (Some(Protocol::Sixel), DEFAULT_CELL)
        );
        let win = parse_replies(b"\x1b[4;480;800t");
        assert_eq!(resolve(&no_env, &win, (80, 24)).cell_px, (10, 20));
        assert_eq!(
            resolve(&no_env, &Replies::default(), (80, 24)).protocol,
            None
        );
        let term = env_of(&[("TERM_PROGRAM", "iTerm.app")]);
        assert_eq!(
            resolve(&term, &Replies::default(), (80, 24)).protocol,
            Some(Protocol::Iterm2)
        );
    }

    #[test]
    fn env_override_wins() {
        let kitty = parse_replies(b"\x1b_Gi=31;OK\x1b\\");
        assert_eq!(
            resolve(&env_of(&[("ORRERY_GRAPHICS", "sixel")]), &kitty, (80, 24)).protocol,
            Some(Protocol::Sixel)
        );
        assert_eq!(
            resolve(&env_of(&[("ORRERY_GRAPHICS", "none")]), &kitty, (80, 24)).protocol,
            None
        );
        assert_eq!(
            resolve(
                &env_of(&[("ORRERY_GRAPHICS", "KITTY")]),
                &Replies::default(),
                (80, 24)
            )
            .protocol,
            Some(Protocol::Kitty)
        );
        assert_eq!(
            resolve(&env_of(&[("ORRERY_GRAPHICS", "bogus")]), &kitty, (80, 24)).protocol,
            Some(Protocol::Kitty)
        );
    }

    struct Canned(VecDeque<Vec<u8>>);
    impl ReplySource for Canned {
        fn read_timeout(&mut self, buf: &mut [u8], _: Duration) -> io::Result<usize> {
            let Some(c) = self.0.pop_front() else {
                return Ok(0);
            };
            buf[..c.len()].copy_from_slice(&c);
            Ok(c.len())
        }
    }

    #[test]
    fn probe_writes_queries_and_stops_at_da1() {
        let mut out = Vec::new();
        let mut input = Canned(VecDeque::from([
            b"\x1b[6;16;8t".to_vec(),
            b"\x1b[?62;4c".to_vec(),
            b"never read".to_vec(),
        ]));
        let caps = probe(&mut out, &mut input, &no_env, (80, 24)).unwrap();
        assert_eq!(
            (caps.protocol, caps.cell_px),
            (Some(Protocol::Sixel), (8, 16))
        );
        let w = String::from_utf8(out).unwrap();
        assert!(w.starts_with("\x1b_Gi=31") && w.contains("\x1b[16t") && w.ends_with("\x1b[c"));
        assert_eq!(input.0.len(), 1);
    }

    #[test]
    fn a_silent_terminal_gives_no_protocol_and_none_writes_nothing() {
        let mut out = Vec::new();
        let caps = probe(&mut out, &mut Canned(VecDeque::new()), &no_env, (80, 24)).unwrap();
        assert_eq!(
            caps,
            Caps {
                protocol: None,
                cell_px: DEFAULT_CELL
            }
        );
        let mut quiet = Vec::new();
        probe(
            &mut quiet,
            &mut Canned(VecDeque::new()),
            &env_of(&[("ORRERY_GRAPHICS", "none")]),
            (80, 24),
        )
        .unwrap();
        assert!(quiet.is_empty());
    }
}

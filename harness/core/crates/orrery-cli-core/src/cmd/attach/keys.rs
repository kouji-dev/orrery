//! The leave key, found in the bytes a terminal sends.
//!
//! An agent turns on keyboard protocols in which Ctrl+Q is no longer one byte, and its terminal is this one: the key
//! comes as the protocol it asked for writes it.
//!
//! | Form | Ctrl+Q |
//! |---|---|
//! | plain | `0x11` |
//! | kitty | `CSI 113;5u`, with other keys, an event and text after |
//! | xterm's modifyOtherKeys | `CSI 27;5;113~` |
//! | win32 input | `CSI 81;16;17;1;8;1_` |
//!
//! Everything else passes on as it came.

use orrery_config::attach::LeaveKey;

/// The longest start of a sequence kept back.
const HELD_MAX: usize = 64;

/// What one read holds.
#[derive(Debug, Default, PartialEq, Eq)]
pub struct Seen {
    /// What goes to the program: up to the leave key, when it was pressed.
    pub pass: Vec<u8>,
    /// The leave key was pressed.
    pub leave: bool,
}

/// Finds the leave key, also when a read cuts it.
#[derive(Debug)]
pub struct Finder {
    key: LeaveKey,
    /// A start that may be the key.
    held: Vec<u8>,
    /// The last byte passed on was an Esc: it is never kept back, since a person may have pressed it alone.
    esc: bool,
}

impl Finder {
    pub fn new(key: LeaveKey) -> Self {
        Self {
            key,
            held: Vec::new(),
            esc: false,
        }
    }

    /// Whether something waits for the rest of it: [`Self::flush`] passes it on when none comes.
    pub fn holds(&self) -> bool {
        !self.held.is_empty()
    }

    /// What was kept back, which was not the key.
    pub fn flush(&mut self) -> Vec<u8> {
        self.esc = false;
        std::mem::take(&mut self.held)
    }

    pub fn feed(&mut self, read: &[u8]) -> Seen {
        let mut data = std::mem::take(&mut self.held);
        data.extend_from_slice(read);
        let esc = std::mem::take(&mut self.esc);
        let mut at = 0;
        while at < data.len() {
            let body = match &data[at..] {
                [0x1b, b'[', ..] => at + 2,
                [b'[', ..] if at == 0 && esc => 1,
                [b, ..] if *b == self.key.byte() => return Self::left(data, at),
                _ => {
                    at += 1;
                    continue;
                }
            };
            let digits = data[body..]
                .iter()
                .take_while(|b| matches!(b, b'0'..=b'9' | b';' | b':'))
                .count();
            let end = body + digits;
            match data.get(end) {
                None if end - at <= HELD_MAX => {
                    self.held = data.split_off(at);
                    // Kept after an Esc that went on: the next read must still know.
                    self.esc = at == 0 && esc;
                    return Seen {
                        pass: data,
                        leave: false,
                    };
                }
                Some(last) if self.is_leave(&data[body..end], *last) => {
                    return Self::left(data, at);
                }
                _ => at = end,
            }
        }
        self.esc = data.last() == Some(&0x1b);
        Seen {
            pass: data,
            leave: false,
        }
    }

    fn left(mut data: Vec<u8>, at: usize) -> Seen {
        data.truncate(at);
        Seen {
            pass: data,
            leave: true,
        }
    }

    /// `params` and the sequence's last byte are the leave key pressed, lock keys on or not.
    fn is_leave(&self, params: &[u8], last: u8) -> bool {
        let Ok(params) = std::str::from_utf8(params) else {
            return false;
        };
        let fields: Vec<&str> = params.split(';').collect();
        let number = |field: &str| field.parse::<u32>().ok();
        let key = u32::from(self.key.key());
        let is_key = |code: Option<u32>| {
            code.and_then(char::from_u32)
                .is_some_and(|c| u32::from(c.to_ascii_lowercase()) == key)
        };
        // Shift 1, Alt 2, Ctrl 4, Super 8, Hyper 16, Meta 32; the lock keys above them do not count.
        let ctrl = |mods: &str| number(mods).is_some_and(|m| m.wrapping_sub(1) & 0x3f == 4);
        match (last, &fields[..]) {
            (b'u', [codes, mods, ..]) => {
                let mut codes = codes.split(':');
                let (code, base) = (codes.next(), codes.nth(1));
                let (mods, event) = mods.split_once(':').unwrap_or((*mods, "1"));
                // `base`: the key's place on a US keyboard, for a layout of other letters.
                (is_key(code.and_then(number)) || is_key(base.and_then(number)))
                    && ctrl(mods)
                    && event != "3"
            }
            (b'~', ["27", mods, code]) => ctrl(mods) && is_key(number(code)),
            (b'_', [vk, _, unit, "1", state, ..]) => {
                // Either Alt 1 and 2, either Ctrl 4 and 8, Shift 16.
                let state = number(state).unwrap_or(0);
                let held = state & 0x0c != 0 && state & 0x13 == 0;
                let letter = self.key.key().is_ascii_alphabetic() && is_key(number(vk));
                held && (letter || number(unit) == Some(u32::from(self.key.byte())))
            }
            _ => false,
        }
    }
}

/// Whether `data` holds a key a person pressed, and not only what a terminal sends by itself: focus, the mouse, its
/// answers to a program. Asked while the screen is paused, where a key brings the session back.
pub fn has_key(data: &[u8]) -> bool {
    let mut rest = data;
    while let Some((first, after)) = rest.split_first() {
        let len = match (first, after) {
            (0x1b, [b'[', body @ ..]) => {
                let Some(end) = body.iter().position(|b| (0x40..=0x7e).contains(b)) else {
                    return false;
                };
                let own = match body[end] {
                    b'I' | b'O' | b'R' | b'c' | b'n' | b'm' | b't' | b'y' => true,
                    b'M' | b'u' => matches!(body.first(), Some(b'<' | b'?' | b'M')),
                    // A key let go, as win32 input writes it.
                    b'_' => body[..end].split(|b| *b == b';').nth(3) != Some(b"1"),
                    _ => false,
                };
                if !own {
                    return true;
                }
                // The old mouse form has three bytes more.
                let more = if end == 0 && body[0] == b'M' { 3 } else { 0 };
                3 + end + more
            }
            (0x1b, [b']' | b'P' | b'_', text @ ..]) => {
                let Some(end) = text.iter().position(|b| matches!(b, 0x07 | 0x1b)) else {
                    return false;
                };
                2 + end + if text[end] == 0x07 { 1 } else { 2 }
            }
            _ => return true,
        };
        rest = rest.get(len..).unwrap_or_default();
    }
    false
}

#[cfg(test)]
mod tests {
    use super::*;

    fn finder(key: &str) -> Finder {
        Finder::new(LeaveKey::parse(key).unwrap())
    }

    /// `bytes` in two reads cut at `at`, then silence: what passed, and whether it left.
    fn cut(key: &str, bytes: &[u8], at: usize) -> (Vec<u8>, bool) {
        let mut f = finder(key);
        let mut pass = Vec::new();
        for read in [&bytes[..at], &bytes[at..]] {
            let seen = f.feed(read);
            pass.extend(seen.pass);
            if seen.leave {
                return (pass, true);
            }
        }
        pass.extend(f.flush());
        (pass, false)
    }

    #[test]
    fn the_leave_key_is_found_in_every_form_and_nothing_else_is() {
        let leaves: [(&str, &[u8]); 15] = [
            ("ctrl+q", b"\x11"),
            ("ctrl+]", b"\x1d"),
            ("ctrl+q", b"\x1b[113;5u"),
            ("ctrl+q", b"\x1b[113;5:1u"),
            ("ctrl+q", b"\x1b[113;5:2u"),
            ("ctrl+q", b"\x1b[113;5;17u"),
            // Caps Lock and Num Lock on.
            ("ctrl+q", b"\x1b[113;197u"),
            ("ctrl+q", b"\x1b[113:81:113;69:1u"),
            // The same key on a Russian layout.
            ("ctrl+q", b"\x1b[1081::113;5u"),
            ("ctrl+]", b"\x1b[93;5u"),
            ("ctrl+q", b"\x1b[27;5;113~"),
            ("ctrl+q", b"\x1b[27;5;81~"),
            ("ctrl+q", b"\x1b[81;16;17;1;8;1_"),
            ("ctrl+q", b"\x1b[81;16;17;1;164;1_"),
            ("ctrl+]", b"\x1b[221;27;29;1;8;1_"),
        ];
        for (key, form) in leaves {
            let shown = String::from_utf8_lossy(form);
            let whole = finder(key).feed(&[b"ls ", form, b"rest"].concat());
            assert!(whole.leave, "{shown:?}");
            assert_eq!(whole.pass, b"ls ", "{shown:?}: what came before goes on");
            for at in 0..=form.len() {
                let (pass, left) = cut(key, form, at);
                assert!(left, "{shown:?} cut at {at}");
                // An Esc alone at the end of a read is a key of its own.
                let sent: &[u8] = if at == 1 && form[0] == 0x1b {
                    b"\x1b"
                } else {
                    b""
                };
                assert_eq!(pass, sent, "{shown:?} cut at {at}");
            }
        }
        let passes: [&[u8]; 14] = [
            b"\x1b",
            b"q",
            b"\x1b[A",
            b"\x1b[1;5C",
            b"\x1bOA",
            "é🚀".as_bytes(),
            b"\x1b[113u",
            // Let go, with Alt, with Shift, and another key.
            b"\x1b[113;5:3u",
            b"\x1b[113;7u",
            b"\x1b[113;6u",
            b"\x1b[97;5u",
            b"\x1b[81;16;17;0;8;1_",
            b"\x1b[200~text\x1b[201~",
            b"\x1b[<64;10;5M\x1b[24;80R",
        ];
        for form in passes {
            let shown = String::from_utf8_lossy(form);
            for at in 0..=form.len() {
                let (pass, left) = cut("ctrl+q", form, at);
                assert!(!left, "{shown:?} cut at {at}");
                assert_eq!(pass, form, "{shown:?} cut at {at}");
            }
        }
        // A lone Esc is never kept back; the start of a sequence is, and only so long.
        let mut f = finder("ctrl+q");
        assert_eq!(f.feed(b"\x1b").pass, b"\x1b");
        assert!(!f.holds());
        assert_eq!(f.feed(b"a\x1b[113").pass, b"a");
        assert!(f.holds());
        assert_eq!(f.flush(), b"\x1b[113");
        let long = [&b"\x1b["[..], &[b'1'; 100]].concat();
        assert_eq!(f.feed(&long).pass, long);
    }

    #[test]
    fn a_key_is_told_from_what_a_terminal_says_by_itself() {
        let own: [&[u8]; 9] = [
            b"",
            b"\x1b[I",
            b"\x1b[24;80R\x1b[?62c",
            b"\x1b[<0;10;5M\x1b[<0;10;5m",
            b"\x1b[M !!",
            b"\x1b]11;rgb:0/0/0\x1b\\",
            b"\x1bP>|x\x1b\\",
            b"\x1b[?1u",
            b"\x1b[81;16;17;0;8;1_",
        ];
        for data in own {
            assert!(!has_key(data), "{:?}", String::from_utf8_lossy(data));
        }
        let keys: [&[u8]; 6] = [
            b"a",
            b"\x1b",
            b"\x1b[A",
            b"\x1b[97;5u",
            b"\x1b[I ",
            b"\x1b[65;30;97;1;0;1_",
        ];
        for data in keys {
            assert!(has_key(data), "{:?}", String::from_utf8_lossy(data));
        }
    }
}

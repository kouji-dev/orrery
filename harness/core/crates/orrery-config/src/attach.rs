//! `[attach]`: the key that leaves a session of the app opened in a terminal (decision 0224).
//!
//! ```toml
//! [attach]
//! leave = "ctrl+q"   # Ctrl with a letter, ] or \
//! ```
//!
//! Read from the person's own `config.toml` only: a repository does not choose which key reaches their programs.

use std::path::Path;

/// The key it is read from.
pub const LEAVE_KEY: &str = "attach.leave";

/// Ctrl with a letter, `]` or `\`.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub struct LeaveKey(u8);

impl Default for LeaveKey {
    fn default() -> Self {
        Self(b'q')
    }
}

impl std::fmt::Display for LeaveKey {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "Ctrl+{}", char::from(self.0.to_ascii_uppercase()))
    }
}

impl LeaveKey {
    /// The key held with Ctrl: a lowercase letter, `]` or `\`.
    #[must_use]
    pub fn key(self) -> u8 {
        self.0
    }

    /// The byte a terminal sends for it.
    #[must_use]
    pub fn byte(self) -> u8 {
        self.0 & 0x1f
    }

    /// Read `ctrl+<key>`, in any case.
    ///
    /// # Errors
    ///
    /// Another form, or a key a program lives by: what to write.
    pub fn parse(spec: &str) -> Result<Self, String> {
        let wanted = "write Ctrl with a letter, ] or \\, such as \"ctrl+q\" or \"ctrl+]\"";
        let lower = spec.trim().to_ascii_lowercase();
        let key = match lower.strip_prefix("ctrl+").map(str::as_bytes) {
            Some(&[key @ (b'a'..=b'z' | b']' | b'\\')]) => key,
            _ => return Err(wanted.to_owned()),
        };
        let taken = match key {
            b'c' => "Ctrl+C interrupts a program",
            b'd' => "Ctrl+D ends a program's input",
            b'z' => "Ctrl+Z suspends a program",
            b'h' => "Ctrl+H is Backspace in a terminal",
            b'i' => "Ctrl+I is Tab in a terminal",
            b'j' | b'm' => "it is Enter in a terminal",
            _ => return Ok(Self(key)),
        };
        Err(format!("{taken}: {wanted}"))
    }
}

/// `attach.leave` in the config file at `path` (the person's `config.toml`): Ctrl+Q when the file or the key is absent.
///
/// # Errors
///
/// The file does not parse, or the key is not one that can leave: naming the fix.
pub fn leave(path: &Path) -> Result<LeaveKey, String> {
    let text = match std::fs::read_to_string(path) {
        Ok(text) => text,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(LeaveKey::default()),
        Err(e) => return Err(format!("could not read {}: {e}", path.display())),
    };
    let table: toml::Table = toml::from_str(&text).map_err(|e| {
        format!(
            "{} does not parse: {e}; fix the file, then try again",
            path.display()
        )
    })?;
    let Some(value) = table.get("attach").and_then(|a| a.get("leave")) else {
        return Ok(LeaveKey::default());
    };
    value
        .as_str()
        .map_or_else(
            || Err("write the key in quotes, such as \"ctrl+q\"".to_owned()),
            LeaveKey::parse,
        )
        .map_err(|why| format!("`{LEAVE_KEY} = {value}` in {}: {why}", path.display()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_leave_key_reads_or_says_the_fix() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("config.toml");
        let read = |text: &str| {
            std::fs::write(&file, text).unwrap();
            leave(&file)
        };
        assert_eq!(leave(&file).unwrap().to_string(), "Ctrl+Q", "no file");
        assert_eq!(read("model = \"m\"\n").unwrap(), LeaveKey::default());
        for (spec, shown, byte) in [
            ("ctrl+q", "Ctrl+Q", 0x11),
            ("Ctrl+G", "Ctrl+G", 0x07),
            ("ctrl+]", "Ctrl+]", 0x1d),
            ("ctrl+\\\\", "Ctrl+\\", 0x1c),
        ] {
            let key = read(&format!("[attach]\nleave = \"{spec}\"\n")).unwrap();
            assert_eq!((key.to_string().as_str(), key.byte()), (shown, byte));
        }
        for wrong in [
            "\"ctrl+c\"",
            "\"ctrl+d\"",
            "\"ctrl+z\"",
            "\"ctrl+h\"",
            "\"ctrl+i\"",
            "\"ctrl+j\"",
            "\"ctrl+m\"",
            "\"ctrl+[\"",
            "\"enter\"",
            "\"esc\"",
            "\"q\"",
            "\"alt+q\"",
            "\"ctrl+qq\"",
            "\"\"",
            "5",
        ] {
            let why = read(&format!("[attach]\nleave = {wrong}\n")).unwrap_err();
            assert!(
                why.contains("attach.leave") && why.contains("\"ctrl+q\""),
                "{wrong}: {why}"
            );
        }
        assert!(read("[attach\n").unwrap_err().contains("fix the file"));
    }
}

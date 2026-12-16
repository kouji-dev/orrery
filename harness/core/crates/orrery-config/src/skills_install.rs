//! `skills.install`: for which agent CLIs Orrery's own skill and its marked
//! block are installed (decision 0189 §8).
//!
//! ```toml
//! [skills]
//! install = "all"                # every agent CLI found, also one found later
//! # install = "off"              # none: the first-start dialog was closed
//! # install = ["claude", "codex"] # only these
//! ```
//!
//! The desktop's first start writes it; `orrery skills install` and Settings
//! install whatever it says. A start whose key names an agent with no skill
//! yet installs it, so the file alone reproduces the flow (decision 0003).
//! Absent: nobody was asked yet.
//!
//! Read and written by `orrery skills install | uninstall` (plan 64 step 4).

use std::path::Path;

/// The key [`SkillsInstall`] is read from.
pub const SKILLS_INSTALL_KEY: &str = "skills.install";

/// What `skills.install` says.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum SkillsInstall {
    /// `"all"`: every agent CLI found on the machine.
    All,
    /// `"off"`: none.
    Off,
    /// A list of agent CLIs by their launcher id (`"claude"`, `"codex"`).
    Agents(Vec<String>),
}

/// `skills.install` in the config file at `path` (the user's `config.toml`):
/// `None` when the file or the key is absent (nobody was asked yet).
///
/// # Errors
///
/// The file does not parse, or the value is none of the three shapes: naming the fix.
pub fn read(path: &Path) -> Result<Option<SkillsInstall>, String> {
    let text = match std::fs::read_to_string(path) {
        Ok(text) => text,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        Err(e) => return Err(format!("could not read {}: {e}", path.display())),
    };
    let table: toml::Table = toml::from_str(&text).map_err(|e| {
        format!(
            "{} does not parse: {e}; fix the file, then try again",
            path.display()
        )
    })?;
    let wrong = |v: &toml::Value| {
        format!(
            "`{SKILLS_INSTALL_KEY} = {v}` in {}: write \"all\", \"off\" or a list of agent ids such as [\"claude\", \"codex\"]",
            path.display()
        )
    };
    match table.get("skills").and_then(|s| s.get("install")) {
        None => Ok(None),
        Some(toml::Value::String(s)) if s == "all" => Ok(Some(SkillsInstall::All)),
        Some(toml::Value::String(s)) if s == "off" => Ok(Some(SkillsInstall::Off)),
        Some(v @ toml::Value::Array(items)) => items
            .iter()
            .map(|i| i.as_str().map(str::to_owned).ok_or_else(|| wrong(v)))
            .collect::<Result<_, _>>()
            .map(|ids| Some(SkillsInstall::Agents(ids))),
        Some(v) => Err(wrong(v)),
    }
}

/// Write `skills.install` into the config file at `path`, keeping the rest of it.
///
/// # Errors
///
/// The file does not parse or cannot be written: naming the file.
pub fn write(path: &Path, value: &SkillsInstall) -> Result<(), String> {
    let raw = match value {
        SkillsInstall::All => "\"all\"".to_owned(),
        SkillsInstall::Off => "\"off\"".to_owned(),
        SkillsInstall::Agents(ids) => format!(
            "[{}]",
            ids.iter()
                .map(|id| format!("\"{id}\""))
                .collect::<Vec<_>>()
                .join(", ")
        ),
    };
    let mut file = crate::UserConfig::open(path).map_err(|e| e.to_string())?;
    // A string and a list are two TOML types: the old value goes first, or `set_key` refuses the change.
    file.unset_key(SKILLS_INSTALL_KEY)
        .map_err(|e| e.to_string())?;
    file.set_key(SKILLS_INSTALL_KEY, &raw)
        .map_err(|e| e.to_string())?;
    file.save().map_err(|e| e.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_key_round_trips_through_every_shape() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("config.toml");
        assert_eq!(read(&path).unwrap(), None, "no file: nobody was asked");
        std::fs::write(&path, "# mine\n[node]\nidle_minutes = 5\n").unwrap();
        for value in [
            SkillsInstall::All,
            SkillsInstall::Agents(vec!["claude".into(), "codex".into()]),
            SkillsInstall::Off,
        ] {
            write(&path, &value).unwrap();
            assert_eq!(read(&path).unwrap(), Some(value));
        }
        let text = std::fs::read_to_string(&path).unwrap();
        assert!(
            text.contains("# mine") && text.contains("idle_minutes = 5"),
            "{text}"
        );
        std::fs::write(&path, "[skills]\ninstall = 3\n").unwrap();
        assert!(read(&path).unwrap_err().contains("\"all\", \"off\""));
    }
}

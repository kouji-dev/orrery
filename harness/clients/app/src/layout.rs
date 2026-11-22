//! `config-ade.toml` (decision 0146 §2), read by `orrery_config::ade` (both
//! layers, unknown keys refused with the fix); what the app asks of it.

use std::path::Path;

use orrery_config::ade;

/// The app's setup, both layers read.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AdeConfig {
    pub file: ade::AdeConfig,
    pub leader: String,
}

impl AdeConfig {
    /// `~/.orrery/config-ade.toml`, then `<workspace>/.orrery/config-ade.toml`.
    ///
    /// # Errors
    ///
    /// A file that does not parse or holds an unknown key, named, with the fix.
    pub fn load(workspace: &Path) -> Result<Self, String> {
        let file = ade::AdeConfig::load(Some(workspace))
            .map_err(|e| format!("{}: {}", e.file, e.message))?;
        Ok(Self {
            leader: file.leader().to_owned(),
            file,
        })
    }

    /// Where `key` (`changes:panel`) goes: the person's layout first, then
    /// the manifest's `place`, and its order among its neighbours.
    pub fn place(&self, key: &str, manifest: &str) -> (String, usize) {
        let l = &self.file.layout;
        for (place, list) in [
            ("pane.right", &l.right),
            ("pane.left", &l.left),
            ("below", &l.below),
        ] {
            if let Some(i) = list.as_ref().and_then(|l| l.iter().position(|k| k == key)) {
                return (place.to_owned(), i);
            }
        }
        (manifest.to_owned(), usize::MAX)
    }

    /// Columns (sides) or rows (below) of a block, with the screens' defaults
    /// (`design/ade-terminal`).
    pub fn sizes(&self) -> (u16, u16, u16) {
        let s = &self.file.layout.size;
        (
            s.right.unwrap_or(39),
            s.left.unwrap_or(32),
            s.below.unwrap_or(10),
        )
    }
}

/// `ctrl+space` -> (ctrl, alt, the key as the terminal names it).
pub fn parse_leader(spec: &str) -> Option<(bool, bool, String)> {
    let mut ctrl = false;
    let mut alt = false;
    let mut key = None;
    for part in spec.split('+') {
        match part.trim().to_ascii_lowercase().as_str() {
            "ctrl" | "control" => ctrl = true,
            "alt" | "meta" => alt = true,
            "space" => key = Some(" ".to_owned()),
            k if k.chars().count() == 1 => key = Some(k.to_owned()),
            _ => return None,
        }
    }
    Some((ctrl, alt, key?))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_layout_places_a_view_before_its_manifest_does() {
        let file = ade::AdeConfig::parse("[layout]\nright = [\"changes:panel\"]\nleft = [\"files:tree\"]\n[layout.size]\nright = 40\n", "t").unwrap();
        let c = AdeConfig {
            leader: file.leader().to_owned(),
            file,
        };
        assert_eq!(
            c.place("changes:panel", "pane.left"),
            ("pane.right".into(), 0)
        );
        assert_eq!(c.place("files:tree", "pane.right"), ("pane.left".into(), 0));
        assert_eq!(c.place("ci:board", "tab").0, "tab");
        assert_eq!(c.sizes().0, 40);
        assert_eq!(c.leader, "ctrl+space");
    }

    #[test]
    fn a_leader_reads_as_its_keys() {
        assert_eq!(parse_leader("ctrl+space"), Some((true, false, " ".into())));
        assert_eq!(parse_leader("alt+a"), Some((false, true, "a".into())));
        assert_eq!(parse_leader("ctrl+nope"), None);
    }
}

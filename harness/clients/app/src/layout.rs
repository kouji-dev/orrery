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
    /// `[layout] hidden` lists `key`: its block stays off screen.
    pub fn hidden(&self, key: &str) -> bool {
        self.file
            .layout
            .hidden
            .as_ref()
            .is_some_and(|h| h.iter().any(|k| k == key))
    }

    pub fn sizes(&self) -> (u16, u16, u16) {
        let s = &self.file.layout.size;
        (
            s.right.unwrap_or(39),
            s.left.unwrap_or(32),
            s.below.unwrap_or(10),
        )
    }
}

/// Layout mode's Done (decision 0146 §2): `[layout] right/left/below` and
/// `[layout.size]` from `draft` (`{ right: [keys], left, below, size: { right,
/// left, below } }`), written to the workspace's file when it already places
/// views, else to the person's. Writing the same keys by hand does the same.
///
/// # Errors
///
/// A value the file refuses, or a file that cannot be written, with the fix.
pub fn save(workspace: &Path, draft: &serde_json::Value) -> Result<std::path::PathBuf, String> {
    let ws = ade::workspace_path(workspace);
    let places_views = ade::AdeConfig::read(&ws).is_ok_and(|f| {
        let l = f.layout;
        l.right.is_some() || l.left.is_some() || l.below.is_some()
    });
    let path = if places_views {
        ws
    } else {
        ade::user_path().ok_or("no home directory: set ORRERY_HOME, or HOME / USERPROFILE")?
    };
    let fail = |e: ade::AdeError| e.to_string();
    for region in ["right", "left", "below"] {
        let keys: toml_edit::Array = draft[region]
            .as_array()
            .map(|a| a.iter().filter_map(serde_json::Value::as_str).collect())
            .unwrap_or_default();
        ade::set(&path, &["layout", region], toml_edit::value(keys)).map_err(fail)?;
        if let Some(n) = draft["size"][region]
            .as_u64()
            .filter(|n| (1..=500).contains(n))
        {
            ade::set(
                &path,
                &["layout", "size", region],
                toml_edit::value(i64::try_from(n).unwrap_or(1)),
            )
            .map_err(fail)?;
        }
    }
    // Hide lasts across restarts; Commands' Show <view> takes it out again.
    let hidden: toml_edit::Array = draft["hidden"]
        .as_array()
        .map(|a| a.iter().filter_map(serde_json::Value::as_str).collect())
        .unwrap_or_default();
    ade::set(&path, &["layout", "hidden"], toml_edit::value(hidden)).map_err(fail)?;
    Ok(path)
}

/// The shell's `orrery.layout`: saves the draft and has the views placed again.
pub fn serve(core: &crate::host::Core) {
    let c = core.clone();
    core.shell.handle("orrery.layout", move |call| {
        match save(&c.workspace, call.data()) {
            Ok(path) => {
                c.shared.lock().expect("shared").rescan = true;
                call.resolve(serde_json::json!({ "file": path.display().to_string() }));
            }
            Err(why) => call.reject(why),
        }
    });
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
    fn layout_mode_s_done_writes_the_keys_a_person_would() {
        let ws = tempfile::tempdir().unwrap();
        // A workspace that already places views gets the change itself.
        std::fs::create_dir_all(ws.path().join(".orrery")).unwrap();
        std::fs::write(
            ade::workspace_path(ws.path()),
            "# mine\n[layout]\nright = [\"changes:panel\"]\n",
        )
        .unwrap();
        let draft = serde_json::json!({
            "right": [], "left": ["changes:panel"], "below": ["ci-board:runs"],
            "size": { "right": 39, "left": 33, "below": 0 },
            "hidden": ["ci-board:runs"],
        });
        let path = save(ws.path(), &draft).unwrap();
        assert_eq!(path, ade::workspace_path(ws.path()));
        let text = std::fs::read_to_string(&path).unwrap();
        assert!(text.starts_with("# mine"), "{text}");
        let file = ade::AdeConfig::parse(&text, "t").unwrap();
        assert_eq!(file.layout.left, Some(vec!["changes:panel".to_owned()]));
        assert_eq!(file.layout.right, Some(vec![]));
        assert_eq!(file.layout.below, Some(vec!["ci-board:runs".to_owned()]));
        assert_eq!(file.layout.size.left, Some(33));
        assert_eq!(file.layout.hidden, Some(vec!["ci-board:runs".to_owned()]));
        let read = AdeConfig {
            leader: file.leader().to_owned(),
            file: file.clone(),
        };
        assert!(read.hidden("ci-board:runs") && !read.hidden("changes:panel"));
        // 0 is not a size: left out, never written.
        assert_eq!(file.layout.size.below, None);
        // A key the file refuses is refused with its fix, nothing written.
        let bad = serde_json::json!({ "right": ["nocolon"] });
        assert!(
            save(ws.path(), &bad)
                .unwrap_err()
                .contains("<extension>:<surface>")
        );
    }

    #[test]
    fn a_leader_reads_as_its_keys() {
        assert_eq!(parse_leader("ctrl+space"), Some((true, false, " ".into())));
        assert_eq!(parse_leader("alt+a"), Some((false, true, "a".into())));
        assert_eq!(parse_leader("ctrl+nope"), None);
    }
}

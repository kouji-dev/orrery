//! Live changes (platform plan 07): the files of a session's workspace that
//! differ from the git index, as one `orrery.session.changes` event body.
//!
//! `files` is the whole change set, so a client that joins late is current
//! after one event; `changed` is what this flush touched. A `clean` entry in
//! `changed` means the file matches the index again.

use serde::{Deserialize, Serialize};

fn is_false(b: &bool) -> bool {
    !*b
}

/// How a file differs from the index.
#[non_exhaustive]
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(rename_all = "lowercase")]
pub enum ChangeKind {
    /// Not in the index (untracked).
    Added,
    /// In the index, content differs.
    Modified,
    /// In the index, gone from the disk.
    Deleted,
    /// Matches the index again: drop it from the view.
    Clean,
}

/// One file's change, relative to the git index.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
pub struct FileChange {
    /// Path relative to the workspace root, `/`-separated.
    pub path: String,
    /// How it differs.
    pub kind: ChangeKind,
    /// Lines added.
    pub add: u32,
    /// Lines removed.
    pub del: u32,
    /// Binary content: no line counts.
    #[serde(default, skip_serializing_if = "is_false")]
    pub binary: bool,
}

/// Totals of a change set.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
pub struct ChangeTotals {
    /// Files.
    pub files: u64,
    /// Lines added.
    pub add: u64,
    /// Lines removed.
    pub del: u64,
}

/// The body of `orrery.session.changes`.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
pub struct SessionChanges {
    /// The files that changed in this flush.
    pub changed: Vec<FileChange>,
    /// The whole set after it.
    pub files: Vec<FileChange>,
    /// Totals of the whole set.
    pub totals: ChangeTotals,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn shape_matches_the_runner_readme() {
        let c = SessionChanges {
            changed: vec![FileChange { path: "a.rs".into(), kind: ChangeKind::Modified, add: 2, del: 1, binary: false }],
            files: vec![FileChange { path: "b.png".into(), kind: ChangeKind::Added, add: 0, del: 0, binary: true }],
            totals: ChangeTotals { files: 1, add: 0, del: 0 },
        };
        let v = serde_json::to_value(&c).unwrap();
        assert_eq!(v["changed"][0], serde_json::json!({"path":"a.rs","kind":"modified","add":2,"del":1}));
        assert_eq!(v["files"][0]["binary"], true);
        assert_eq!(serde_json::from_value::<SessionChanges>(v).unwrap(), c);
    }
}

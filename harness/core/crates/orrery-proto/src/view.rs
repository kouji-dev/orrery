//! A view's machine calls (harness decision 0143): node-level requests the
//! node checks against the calling extension's `[requires]` before it runs
//! anything.
//!
//! ```json
//! {"t":"view.exec","id":"r3","ext":"changes","surface":"panel","cmd":"git","args":["status","--porcelain=v1","-z"],"cwd":"C:/p/shop"}
//! {"t":"reply","reqId":"r3","ok":true,"value":{"code":0,"stdout":"…","stderr":"","truncated":false}}
//! {"t":"reply","reqId":"r4","ok":false,"refused":{"why":"…","fix":"…"}}
//! {"t":"view.changed","watch":"w-1","path":"C:/p/shop/src/a.rs"}
//! {"t":"view.call","id":"r5","ext":"review","surface":"panel","method":"summary","params":{"file":"a.rs"}}
//! {"t":"reply","reqId":"r5","ok":true,"value":{"lines":3}}
//! ```
//!
//! `view.call` reaches the extension's own process (decision 0151): its reply
//! `value` is what the method returned. `view.fetch` is a JSON surface's
//! `http` feed, fetched by the node (decision 0155).
//!
//! `ext` and `surface` are filled in by the app's host, never by the view.

use serde::{Deserialize, Serialize};

/// The tag prefix every view call carries.
pub const VIEW_PREFIX: &str = "view.";

/// The most output `view.exec` answers with, and the largest file `view.read`
/// reads whole, or the largest part of one it reads: 4 MiB.
pub const VIEW_CAP_BYTES: usize = 4 * 1024 * 1024;

/// The largest image `view.image` reads: 5 MiB.
pub const VIEW_IMAGE_CAP_BYTES: usize = 5 * 1024 * 1024;

/// A call refused by policy: why, and what to do about it. Sent as
/// `refused` beside `error` in a reply.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, thiserror::Error)]
#[error("{why}; {fix}")]
pub struct Refused {
    /// What was refused, and on what grounds.
    pub why: String,
    /// What the person or the author does to allow it.
    pub fix: String,
}

impl Refused {
    /// A refusal.
    #[must_use]
    pub fn new(why: impl Into<String>, fix: impl Into<String>) -> Self {
        Self {
            why: why.into(),
            fix: fix.into(),
        }
    }
}

/// A view's machine call (module docs). Every variant names the extension
/// and the surface it comes from.
#[non_exhaustive]
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "t")]
pub enum ViewRequest {
    /// Run a program to its end. Answers `{ code, stdout, stderr, truncated }`.
    #[serde(rename = "view.exec")]
    Exec {
        /// The extension's id.
        ext: String,
        /// The surface's id.
        surface: String,
        /// The program.
        cmd: String,
        /// Its arguments.
        #[serde(default)]
        args: Vec<String>,
        /// Where it runs.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        cwd: Option<String>,
    },
    /// Read a text file. Answers `{ text }` for a whole one, up to
    /// [`VIEW_CAP_BYTES`]; with `from`, the part of a file of any size that
    /// starts there: `{ text, from, to, size, modified }`, `modified` in
    /// milliseconds since 1970. `lossy: true` with either: not UTF-8. The next part starts at `to`; past the end, the
    /// part is empty. A node from before `from` ignores it.
    #[serde(rename = "view.read")]
    Read {
        /// The extension's id.
        ext: String,
        /// The surface's id.
        surface: String,
        /// The file: absolute, or relative to `cwd`.
        path: String,
        /// The byte the part starts at.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        from: Option<u64>,
        /// What a relative `path` is relative to.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        cwd: Option<String>,
    },
    /// Read an image file (png, jpg, jpeg, gif, webp, svg: by its name and
    /// its first bytes) up to [`VIEW_IMAGE_CAP_BYTES`], under the same grant
    /// as `view.read`. Answers `{ mime, base64 }`.
    #[serde(rename = "view.image")]
    Image {
        /// The extension's id.
        ext: String,
        /// The surface's id.
        surface: String,
        /// The file: absolute, or relative to `cwd`.
        path: String,
        /// What a relative `path` is relative to.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        cwd: Option<String>,
    },
    /// Write a text file. Answers `{}`.
    #[serde(rename = "view.write")]
    Write {
        /// The extension's id.
        ext: String,
        /// The surface's id.
        surface: String,
        /// The file: absolute, or relative to `cwd`.
        path: String,
        /// Its new content.
        text: String,
        /// What a relative `path` is relative to.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        cwd: Option<String>,
    },
    /// Make one folder inside `cwd` (its parent exists). Answers `{}`.
    #[serde(rename = "view.mkdir")]
    Mkdir {
        /// The extension's id.
        ext: String,
        /// The surface's id.
        surface: String,
        /// The new folder: absolute, or relative to `cwd`.
        path: String,
        /// The agent's folder: `path` must be inside it, never it.
        cwd: String,
    },
    /// Rename or move `from` to `to`, both inside `cwd`; `to` must not exist.
    /// Answers `{}`.
    #[serde(rename = "view.rename")]
    Rename {
        /// The extension's id.
        ext: String,
        /// The surface's id.
        surface: String,
        /// What is renamed: absolute, or relative to `cwd`.
        from: String,
        /// Its new path: absolute, or relative to `cwd`.
        to: String,
        /// The agent's folder: both paths must be inside it, never it.
        cwd: String,
    },
    /// Delete a file, a link (never what it points to) or a folder with all
    /// it holds, inside `cwd`. Answers `{}`.
    #[serde(rename = "view.remove")]
    Remove {
        /// The extension's id.
        ext: String,
        /// The surface's id.
        surface: String,
        /// What is deleted: absolute, or relative to `cwd`.
        path: String,
        /// The agent's folder: `path` must be inside it, never it.
        cwd: String,
    },
    /// Move a file, a link or a folder inside `cwd` to the system's Recycle
    /// Bin or Trash, checked as `view.remove` is. Answers `{}`.
    #[serde(rename = "view.trash")]
    Trash {
        /// The extension's id.
        ext: String,
        /// The surface's id.
        surface: String,
        /// What is moved: absolute, or relative to `cwd`.
        path: String,
        /// The agent's folder: `path` must be inside it, never it.
        cwd: String,
    },
    /// A folder's entries. Answers `{ entries: [{ name, dir }] }`.
    #[serde(rename = "view.list")]
    List {
        /// The extension's id.
        ext: String,
        /// The surface's id.
        surface: String,
        /// The folder: absolute, or relative to `cwd`.
        path: String,
        /// What a relative `path` is relative to.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        cwd: Option<String>,
    },
    /// Tell this connection when anything under `path` changes, as
    /// `view.changed` frames. Answers `{ watch }`.
    #[serde(rename = "view.watch")]
    Watch {
        /// The extension's id.
        ext: String,
        /// The surface's id.
        surface: String,
        /// The file or folder: absolute, or relative to `cwd`.
        path: String,
        /// What a relative `path` is relative to.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        cwd: Option<String>,
    },
    /// Call a method the extension's own process serves (decision 0151): one
    /// of its `[provides] calls`. Answers what the method returned.
    #[serde(rename = "view.call")]
    Call {
        /// The extension's id.
        ext: String,
        /// The surface's id.
        surface: String,
        /// The method: one of its `[provides] calls`.
        method: String,
        /// What the method is given.
        #[serde(default)]
        params: serde_json::Value,
    },
    /// A GET for a JSON surface's `http` feed (decision 0155), checked
    /// against `[requires] net` and the feed's address rules. Answers
    /// `{ status, text, truncated }`.
    #[serde(rename = "view.fetch")]
    Fetch {
        /// The extension's id.
        ext: String,
        /// The surface's id.
        surface: String,
        /// The URL, settings already placed; no `${/creds/…}`.
        url: String,
        /// Request headers.
        #[serde(default, skip_serializing_if = "std::collections::BTreeMap::is_empty")]
        headers: std::collections::BTreeMap<String, String>,
    },
    /// Stop a watch. Answers `{}`.
    #[serde(rename = "view.unwatch")]
    Unwatch {
        /// The extension's id.
        ext: String,
        /// The surface's id.
        surface: String,
        /// The id `view.watch` answered.
        watch: String,
    },
}

impl ViewRequest {
    /// The extension and the surface the call comes from.
    #[must_use]
    pub fn origin(&self) -> (&str, &str) {
        match self {
            Self::Exec { ext, surface, .. }
            | Self::Read { ext, surface, .. }
            | Self::Image { ext, surface, .. }
            | Self::Write { ext, surface, .. }
            | Self::Mkdir { ext, surface, .. }
            | Self::Rename { ext, surface, .. }
            | Self::Remove { ext, surface, .. }
            | Self::Trash { ext, surface, .. }
            | Self::List { ext, surface, .. }
            | Self::Watch { ext, surface, .. }
            | Self::Call { ext, surface, .. }
            | Self::Fetch { ext, surface, .. }
            | Self::Unwatch { ext, surface, .. } => (ext, surface),
        }
    }
}

/// A frame a watch streams: something under `path` changed; read it again.
#[non_exhaustive]
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "t")]
pub enum ViewFrame {
    /// Something changed.
    #[serde(rename = "view.changed")]
    Changed {
        /// The id `view.watch` answered.
        watch: String,
        /// What changed.
        path: String,
    },
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_wire_reads_as_the_plan_writes_it() {
        let exec: ViewRequest = serde_json::from_str(
            r#"{"t":"view.exec","id":"r3","ext":"changes","surface":"panel","cmd":"git","args":["status"],"cwd":"C:/p/shop"}"#,
        )
        .unwrap();
        assert_eq!(exec.origin(), ("changes", "panel"));
        let call: ViewRequest = serde_json::from_str(
            r#"{"t":"view.call","id":"r5","ext":"review","surface":"panel","method":"summary"}"#,
        )
        .unwrap();
        assert_eq!(call.origin(), ("review", "panel"));
        let changed = ViewFrame::Changed {
            watch: "w-1".into(),
            path: "a".into(),
        };
        assert_eq!(
            serde_json::to_string(&changed).unwrap(),
            r#"{"t":"view.changed","watch":"w-1","path":"a"}"#
        );
        let r = serde_json::to_value(Refused::new("no", "do this")).unwrap();
        assert_eq!(r, serde_json::json!({ "why": "no", "fix": "do this" }));
    }
}

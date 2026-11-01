//! The person's own actions on a session's workspace (harness decision 0051).
//!
//! Three node-level requests, answered by the node that holds the session, on
//! every control path (`POST /control`, the pipe, the WebSocket, through the
//! relay), beside `sessions.list` and `sessions.new`:
//!
//! ```json
//! {"t":"workspace.read","id":"r1","session":"<id>","path":"src/main.rs"}
//! {"t":"workspace.read","id":"r4","session":"<id>","path":"src/main.rs","base":true}
//! {"t":"workspace.commit","id":"r2","session":"<id>","message":"fix the build","paths":["src/main.rs"]}
//! {"t":"workspace.push","id":"r3","session":"<id>"}
//! ```
//!
//! They are made **by the person**, not by the agent: no tool call, no policy
//! token, no consent prompt. The node records each as the person's in its
//! audit stream (`person.action`). The agent's own `git.commit` / `git.push`
//! stay tools, gated by the permission lists (decision 0046 §7).
//!
//! An answer is [`WorkspaceFile`], [`WorkspaceCommitted`] or
//! [`WorkspacePushed`]; a refusal is a reply with `ok: false`, a stable
//! [`WorkspaceErrorCode`] in `code` and a message that says the fix.

use serde::{Deserialize, Serialize};

fn is_false(b: &bool) -> bool {
    !*b
}

/// The `t` of [`WorkspaceRequest::Read`].
pub const WORKSPACE_READ: &str = "workspace.read";
/// The `t` of [`WorkspaceRequest::Commit`].
pub const WORKSPACE_COMMIT: &str = "workspace.commit";
/// The `t` of [`WorkspaceRequest::Push`].
pub const WORKSPACE_PUSH: &str = "workspace.push";

/// The largest file `workspace.read` answers with: 1 MiB.
pub const READ_CAP_BYTES: u64 = 1 << 20;

/// A request on a session's workspace (module docs).
#[non_exhaustive]
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(tag = "t")]
pub enum WorkspaceRequest {
    /// One file's text.
    #[serde(rename = "workspace.read")]
    Read {
        /// The request's id, echoed as the reply's `reqId`.
        #[serde(default)]
        id: String,
        /// The session whose workspace it reads.
        session: String,
        /// The file, relative to the workspace (an absolute path inside it is
        /// taken too). Never outside it.
        path: String,
        /// Read the file as git's index holds it — what the live changes
        /// (`orrery.session.changes`) are measured against — instead of the
        /// disk (harness decision 0056). Not in the index: `not_found`.
        #[serde(default, skip_serializing_if = "is_false")]
        base: bool,
    },
    /// Commit the workspace's changes.
    #[serde(rename = "workspace.commit")]
    Commit {
        /// The request's id.
        #[serde(default)]
        id: String,
        /// The session whose workspace it commits.
        session: String,
        /// The commit message.
        message: String,
        /// Only these paths, relative to the workspace. Absent: every change
        /// (new, modified and deleted files).
        #[serde(default, skip_serializing_if = "Option::is_none")]
        paths: Option<Vec<String>>,
    },
    /// Push the workspace's branch to its remote.
    #[serde(rename = "workspace.push")]
    Push {
        /// The request's id.
        #[serde(default)]
        id: String,
        /// The session whose workspace it pushes.
        session: String,
    },
}

impl WorkspaceRequest {
    /// The session it names.
    #[must_use]
    pub fn session(&self) -> &str {
        match self {
            Self::Read { session, .. }
            | Self::Commit { session, .. }
            | Self::Push { session, .. } => session,
        }
    }

    /// Its `t`.
    #[must_use]
    pub fn tag(&self) -> &'static str {
        match self {
            Self::Read { .. } => WORKSPACE_READ,
            Self::Commit { .. } => WORKSPACE_COMMIT,
            Self::Push { .. } => WORKSPACE_PUSH,
        }
    }

    /// Whether `t` names one of these requests.
    #[must_use]
    pub fn is_tag(t: &str) -> bool {
        matches!(t, WORKSPACE_READ | WORKSPACE_COMMIT | WORKSPACE_PUSH)
    }
}

/// The answer to `workspace.read`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
pub struct WorkspaceFile {
    /// The path as asked.
    pub path: String,
    /// The file's text (UTF-8).
    pub text: String,
    /// Its size on disk, in bytes.
    pub bytes: u64,
    /// The index side (asked with `base`, decision 0057). A node older than decision 0056
    /// never sets it: it ignores `base` and answers with the working file.
    #[serde(default, skip_serializing_if = "is_false")]
    pub base: bool,
}

/// The answer to `workspace.commit`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
pub struct WorkspaceCommitted {
    /// The new commit, in full.
    pub sha: String,
}

/// The answer to `workspace.push`: git ran, and this is what it said.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
pub struct WorkspacePushed {
    /// Whether the push went through. `false` when the remote refused it
    /// (rejected, no access, timed out): `output` says why.
    pub ok: bool,
    /// What `git push` printed.
    pub output: String,
}

/// Why a workspace request was refused: stable, for a client to branch on.
#[non_exhaustive]
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum WorkspaceErrorCode {
    /// A field is missing or empty.
    BadRequest,
    /// The node holds no such session.
    NoSession,
    /// The session has no workspace on this node.
    NoWorkspace,
    /// This listener or build does not do workspace actions.
    Unavailable,
    /// The path is outside the session's workspace.
    OutsideWorkspace,
    /// No file there.
    NotFound,
    /// A directory, not a file.
    NotAFile,
    /// Larger than [`READ_CAP_BYTES`].
    TooLarge,
    /// Not UTF-8 text.
    Binary,
    /// The workspace is not a git repository.
    NotARepository,
    /// No change to commit.
    NothingToCommit,
    /// git does not know who is committing.
    NoIdentity,
    /// The workspace has no remote to push to.
    NoRemote,
    /// git is not installed on the node's machine.
    GitMissing,
    /// git refused, for a reason in the message.
    Git,
    /// The file system refused.
    Io,
}

impl WorkspaceErrorCode {
    /// The code as it is on the wire.
    #[must_use]
    pub fn as_str(self) -> &'static str {
        match self {
            Self::BadRequest => "bad_request",
            Self::NoSession => "no_session",
            Self::NoWorkspace => "no_workspace",
            Self::Unavailable => "unavailable",
            Self::OutsideWorkspace => "outside_workspace",
            Self::NotFound => "not_found",
            Self::NotAFile => "not_a_file",
            Self::TooLarge => "too_large",
            Self::Binary => "binary",
            Self::NotARepository => "not_a_repository",
            Self::NothingToCommit => "nothing_to_commit",
            Self::NoIdentity => "no_identity",
            Self::NoRemote => "no_remote",
            Self::GitMissing => "git_missing",
            Self::Git => "git",
            Self::Io => "io",
        }
    }
}

impl std::fmt::Display for WorkspaceErrorCode {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(self.as_str())
    }
}

/// A refused workspace request: its code and what to do.
#[derive(
    Clone, Debug, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema, thiserror::Error,
)]
#[error("{message}")]
pub struct WorkspaceFailure {
    /// Why, for a program.
    pub code: WorkspaceErrorCode,
    /// Why, for a person, with the fix.
    pub message: String,
}

impl WorkspaceFailure {
    /// A refusal.
    #[must_use]
    pub fn new(code: WorkspaceErrorCode, message: impl Into<String>) -> Self {
        Self {
            code,
            message: message.into(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn workspace_requests_parse_as_written() {
        let read: WorkspaceRequest = serde_json::from_value(serde_json::json!({
            "t": "workspace.read", "id": "r1", "session": "s", "path": "a.txt",
        }))
        .unwrap();
        assert_eq!(read.tag(), WORKSPACE_READ);
        assert_eq!(read.session(), "s");
        assert!(
            matches!(read, WorkspaceRequest::Read { base: false, .. }),
            "the disk unless asked"
        );
        let base: WorkspaceRequest = serde_json::from_value(serde_json::json!({
            "t": "workspace.read", "session": "s", "path": "a.txt", "base": true,
        }))
        .unwrap();
        assert!(matches!(base, WorkspaceRequest::Read { base: true, .. }));
        assert!(
            serde_json::to_value(&read).unwrap().get("base").is_none(),
            "absent when false"
        );
        let commit: WorkspaceRequest = serde_json::from_value(serde_json::json!({
            "t": "workspace.commit", "id": "r2", "session": "s", "message": "m",
        }))
        .unwrap();
        assert!(matches!(
            commit,
            WorkspaceRequest::Commit { paths: None, .. }
        ));
        let push: WorkspaceRequest =
            serde_json::from_value(serde_json::json!({ "t": "workspace.push", "session": "s" }))
                .unwrap();
        assert_eq!(push.tag(), WORKSPACE_PUSH);
        assert!(WorkspaceRequest::is_tag("workspace.push"));
        assert!(!WorkspaceRequest::is_tag("sessions.list"));
    }

    #[test]
    fn workspace_codes_are_their_wire_names() {
        for code in [
            WorkspaceErrorCode::TooLarge,
            WorkspaceErrorCode::OutsideWorkspace,
            WorkspaceErrorCode::NothingToCommit,
        ] {
            assert_eq!(
                serde_json::to_value(code).unwrap(),
                serde_json::json!(code.as_str())
            );
        }
    }
}

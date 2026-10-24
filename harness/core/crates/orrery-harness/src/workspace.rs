//! The person's own actions on a session's workspace (harness decision 0051):
//! the door from the node to core's [`orrery_workspace`].
//!
//! These actions are core's (decision 0051), not the git extension's: git *as
//! an extension* runs as a process (plan 39 P5), and the facade names no
//! extension crate to reach them (plan 39 P9).

use std::path::Path;

use orrery_proto::{
    WorkspaceCommitted, WorkspaceFailure, WorkspaceFile, WorkspacePushed, WorkspaceRequest,
};

/// Answer one workspace request on the workspace at `root`, as JSON.
///
/// # Errors
///
/// The refusal, with its code and the fix.
pub fn answer(
    root: &Path,
    request: &WorkspaceRequest,
) -> Result<serde_json::Value, WorkspaceFailure> {
    let value = match request {
        WorkspaceRequest::Read { path, base, .. } => serde_json::to_value(if *base {
            read_base(root, path)?
        } else {
            read(root, path)?
        }),
        WorkspaceRequest::Commit { message, paths, .. } => {
            serde_json::to_value(commit(root, message, paths.as_deref())?)
        }
        WorkspaceRequest::Push { .. } => serde_json::to_value(push(root)?),
        #[allow(unreachable_patterns)]
        other => {
            return Err(WorkspaceFailure::new(
                orrery_proto::WorkspaceErrorCode::BadRequest,
                format!(
                    "`{}` is not a workspace request this build knows",
                    other.tag()
                ),
            ));
        }
    };
    value.map_err(|e| WorkspaceFailure::new(orrery_proto::WorkspaceErrorCode::Io, e.to_string()))
}

/// `workspace.read`.
///
/// # Errors
///
/// The refusal.
pub fn read(root: &Path, path: &str) -> Result<WorkspaceFile, WorkspaceFailure> {
    orrery_workspace::read(root, path).map_err(Into::into)
}

/// `workspace.read` with `base`: the file as git's index holds it.
///
/// # Errors
///
/// The refusal.
pub fn read_base(root: &Path, path: &str) -> Result<WorkspaceFile, WorkspaceFailure> {
    orrery_workspace::read_base(root, path).map_err(Into::into)
}

/// `workspace.commit`.
///
/// # Errors
///
/// The refusal.
pub fn commit(
    root: &Path,
    message: &str,
    paths: Option<&[String]>,
) -> Result<WorkspaceCommitted, WorkspaceFailure> {
    orrery_workspace::commit(root, message, paths).map_err(Into::into)
}

/// `workspace.push`.
///
/// # Errors
///
/// The refusal.
pub fn push(root: &Path) -> Result<WorkspacePushed, WorkspaceFailure> {
    orrery_workspace::push(root).map_err(Into::into)
}

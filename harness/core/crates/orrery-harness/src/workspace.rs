//! The person's own actions on a session's workspace (harness decision 0051):
//! the door from the node to `orrery-ext-git`'s library half.
//!
//! The node (`orrery-cli`) may not name an extension crate (invariant 5), so
//! it calls these, and this crate — the composition root — calls the git
//! extension's [`workspace`](orrery_ext_git::workspace) functions. A build
//! without the `git-tools` feature answers `unavailable`, naming the feature.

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
    #[cfg(feature = "git-tools")]
    {
        orrery_ext_git::workspace::read(root, path).map_err(Into::into)
    }
    #[cfg(not(feature = "git-tools"))]
    {
        let _ = (root, path);
        Err(unavailable())
    }
}

/// `workspace.read` with `base`: the file as git's index holds it.
///
/// # Errors
///
/// The refusal.
pub fn read_base(root: &Path, path: &str) -> Result<WorkspaceFile, WorkspaceFailure> {
    #[cfg(feature = "git-tools")]
    {
        orrery_ext_git::workspace::read_base(root, path).map_err(Into::into)
    }
    #[cfg(not(feature = "git-tools"))]
    {
        let _ = (root, path);
        Err(unavailable())
    }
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
    #[cfg(feature = "git-tools")]
    {
        orrery_ext_git::workspace::commit(root, message, paths).map_err(Into::into)
    }
    #[cfg(not(feature = "git-tools"))]
    {
        let _ = (root, message, paths);
        Err(unavailable())
    }
}

/// `workspace.push`.
///
/// # Errors
///
/// The refusal.
pub fn push(root: &Path) -> Result<WorkspacePushed, WorkspaceFailure> {
    #[cfg(feature = "git-tools")]
    {
        orrery_ext_git::workspace::push(root).map_err(Into::into)
    }
    #[cfg(not(feature = "git-tools"))]
    {
        let _ = root;
        Err(unavailable())
    }
}

#[cfg(not(feature = "git-tools"))]
fn unavailable() -> WorkspaceFailure {
    WorkspaceFailure::new(
        orrery_proto::WorkspaceErrorCode::Unavailable,
        "this orrery was built without the `git-tools` feature, so it cannot read, commit or push a workspace: install a release build",
    )
}

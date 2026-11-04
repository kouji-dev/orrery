//! Nothing we spawn outlives us.
//!
//! An extension's child process is not the only thing we have to account for:
//! `node` forks, a build tool forks, and `child.kill()` reaches the direct
//! child only. On a force-kill or a crash no shutdown code runs at all, so the
//! guarantee cannot be "we remember to clean up" — it has to be the OS holding
//! the rope.
//!
//! - **Windows**: a Job Object per child, with `JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE`.
//!   The child and everything it spawns inherit the job; when our handle to it
//!   closes — deliberately, or because our process died — the OS kills the tree.
//!   This is `ade/src-tauri/src/runtime/jobobj.rs`'s mechanism, narrowed from
//!   one job for the whole process to one job per extension, because an
//!   extension has to be killable on its own.
//! - **Unix**: the child leads its own process group, and the group is signalled.
//!
//! The system calls are in [`orrery_platform`].

use std::io;

use orrery_platform::{Lead, Limits, Os, Processes, Tree};
use tokio::process::{Child, Command};

/// Holds whatever the OS needs held for a child's tree to die with us.
///
/// Dropping it kills the tree. That is the point: a `Containment` is not a
/// handle you may casually let fall out of scope.
#[derive(Debug)]
pub struct Containment {
    pid: u32,
    tree: Tree,
}

impl Containment {
    /// Set up the command *before* it is spawned: on Unix this gives the child
    /// its own process group; on Windows nothing is needed until the child exists.
    pub fn configure(command: &mut Command) {
        Os::isolate(command.as_std_mut(), Lead::Group, Limits::default());
    }

    /// Take ownership of a spawned child's tree.
    ///
    /// # Errors
    ///
    /// [`io::Error`] when the OS refuses to create or assign the job. The
    /// caller's right move is to kill the child it just spawned: an
    /// uncontainable child is worse than no child.
    pub fn capture(child: &Child) -> io::Result<Self> {
        let pid = child
            .id()
            .ok_or_else(|| io::Error::other("the child has already exited"))?;
        let tree = Os::hold(Limits::default())?.attach(Some(pid))?;
        Ok(Self { pid, tree })
    }

    /// The contained process's id.
    #[must_use]
    pub fn pid(&self) -> u32 {
        self.pid
    }

    /// Kill the child and everything it spawned, now.
    pub fn kill_tree(&self) {
        self.tree.kill();
    }
}

#[cfg(test)]
mod tests {
    use super::Containment;

    /// A process that would outlive us, contained, and then not outliving us.
    #[tokio::test]
    async fn dropping_the_containment_kills_the_tree() {
        // `cmd`/`sh` is on every machine this runs on; no toolchain needed.
        let mut command = if cfg!(windows) {
            let mut c = orrery_ext_api::proc::tokio_command("cmd");
            c.args(["/C", "ping -n 600 127.0.0.1 > NUL"]);
            c
        } else {
            let mut c = orrery_ext_api::proc::tokio_command("sh");
            c.args(["-c", "sleep 600"]);
            c
        };
        command.stdout(std::process::Stdio::null());
        command.stderr(std::process::Stdio::null());
        Containment::configure(&mut command);

        let mut child = command.spawn().expect("a shell starts");
        let containment = Containment::capture(&child).expect("it is contained");
        drop(containment);

        let exited = tokio::time::timeout(std::time::Duration::from_secs(10), async {
            loop {
                if let Ok(Some(status)) = child.try_wait() {
                    return status;
                }
                tokio::time::sleep(std::time::Duration::from_millis(50)).await;
            }
        })
        .await;
        assert!(exited.is_ok(), "the child outlived its containment");
    }
}

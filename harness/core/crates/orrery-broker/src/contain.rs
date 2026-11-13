//! Keeping a spawned process — and everything it spawns — inside the box.
//!
//! The system calls are in [`orrery_platform`]; this is the broker's view of them.
//!
//! Windows uses a per-call **Job Object** created with
//! `JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE`: every process the child starts inherits
//! the job, so closing the handle kills the whole tree even if we crash. Ported
//! from `ade/src-tauri/src/runtime/jobobj.rs`, narrowed from one process-wide
//! job to one job per call so a single call's tree can be killed on its own.
//!
//! Unix puts the child in its own session with `setsid`, so a kill can address
//! the process **group** and reach grandchildren that `Child::kill` never would.
//!
//! # Memory ceilings are not the same everywhere
//!
//! Open question 4 of the plan, decided: **document it and report
//! [`MemoryEnforcement::Unenforced`]**, rather than refusing `memory_bytes`
//! grants on macOS or pretending the sampling is a limit. A refusal makes a
//! portable manifest unportable for a platform difference the manifest did not
//! cause; a lie is worse. The ledger says which one you got.

use orrery_platform::{Hold, Lead, Limits, Os, Processes, Tree};

use crate::error::BrokerError;

/// Whether a memory ceiling is actually being enforced by the operating system.
#[non_exhaustive]
#[derive(Copy, Clone, Debug, PartialEq, Eq, Hash)]
pub enum MemoryEnforcement {
    /// No ceiling was asked for.
    NotRequested,
    /// The kernel will refuse the allocation. Windows job objects, Linux
    /// `RLIMIT_AS`.
    Enforced,
    /// Nothing enforces it; the broker samples and kills after the fact, which
    /// is a real gap and is reported as one. macOS.
    Unenforced,
}

/// What a containment is asked to do.
#[derive(Copy, Clone, Debug, Default)]
pub struct Containment {
    /// The per-process memory ceiling, when one was granted.
    pub memory_bytes: Option<u64>,
    /// A child started with `CREATE_BREAKAWAY_FROM_JOB` may leave the job
    /// (`JOB_OBJECT_LIMIT_BREAKAWAY_OK`). Only [`contain_self`] sets it: a
    /// node that restarts itself starts its successor that way, which must
    /// outlive it. Anything started without the flag stays held.
    pub allow_breakaway: bool,
}

/// The platform's grip on one spawned process tree. Letting go of it ends the
/// tree, on every platform alike: that is what makes a cancelled call, whose
/// future and child are simply dropped, take its grandchildren with it.
#[derive(Debug)]
pub struct Guard {
    enforcement: MemoryEnforcement,
    tree: Tree,
}

impl Guard {
    /// Whether the memory ceiling is real on this platform.
    #[must_use]
    pub fn memory_enforcement(&self) -> MemoryEnforcement {
        self.enforcement
    }

    /// Kill the process and everything it started.
    pub fn kill_tree(&mut self) {
        self.tree.kill();
    }

    /// The process was reaped: on Unix what is left of its group dies now and
    /// its id is never signalled again, since it may be reused.
    pub fn reaped(&mut self) {
        self.tree.reaped();
    }
}

/// Put this process in a job that kills everything it ever starts when it
/// goes (Windows), so no child — an MCP server, a language server, a client,
/// a shell a tool ran — outlives the harness or is left orphaned, and every
/// one of them is a descendant held by the harness's own job.
///
/// Children inherit the job; the per-call jobs of [`contain`] nest inside it
/// (Windows 8+), so a cancelled call still kills only its own tree. Called
/// once, at startup. A no-op elsewhere: on Unix each call already has its own
/// process group.
///
/// # Errors
///
/// When the job cannot be created or this process cannot join it, e.g. an
/// outer job forbids it. The caller carries on without it.
pub fn contain_self() -> Result<(), BrokerError> {
    Os::contain_self().map_err(|e| {
        BrokerError::Unsupported(format!("could not put this process in its job: {e}"))
    })
}

/// Everything the platform needs to do before and after the child starts.
///
/// # Errors
///
/// When the job object cannot be created.
pub fn contain(
    command: &mut tokio::process::Command,
    limits: Containment,
) -> Result<Prepared, BrokerError> {
    let limits = Limits {
        memory_bytes: limits.memory_bytes,
        allow_breakaway: limits.allow_breakaway,
        ..Limits::default()
    };
    Os::isolate(command.as_std_mut(), Lead::Session, limits);
    let hold = Os::hold(limits)
        .map_err(|e| BrokerError::Unsupported(format!("could not create a job object: {e}")))?;
    let enforcement = match (limits.memory_bytes, Os::ENFORCES_MEMORY) {
        (None, _) => MemoryEnforcement::NotRequested,
        (Some(_), true) => MemoryEnforcement::Enforced,
        (Some(_), false) => MemoryEnforcement::Unenforced,
    };
    Ok(Prepared { enforcement, hold })
}

/// The half of containment that has to happen after the child exists.
#[derive(Debug)]
pub struct Prepared {
    enforcement: MemoryEnforcement,
    hold: Hold,
}

impl Prepared {
    /// Take hold of the child that was just started, and let it run: on Windows
    /// it waits, suspended, for this. Kill the child when it fails.
    ///
    /// # Errors
    ///
    /// When the child cannot be assigned to its job.
    pub fn attach(self, child: &tokio::process::Child) -> Result<Guard, BrokerError> {
        let tree = self
            .hold
            .attach(child.id())
            .map_err(|e| BrokerError::Unsupported(format!("could not contain the process: {e}")))?;
        Ok(Guard {
            enforcement: self.enforcement,
            tree,
        })
    }
}

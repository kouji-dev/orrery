//! A client is a `[ui.<id>]` table, an argv and two environment variables.
//!
//! # Why this crate exists
//!
//! The binary used to hold one launcher per client it had heard of: a hardcoded
//! relative path to a bundle, an environment variable to override it, an error
//! enum naming it. A client nobody here had heard of could not be selected at
//! all, because selecting one meant editing an enum.
//!
//! So a client is **described**, not linked. Anybody writes
//!
//! ```toml
//! [ui.acme]
//! label   = "Acme"
//! command = "acme-client"
//! args    = ["--endpoint", "{endpoint}"]
//! probe   = ["acme-client", "--version"]
//! ```
//!
//! into a config layer, and `--ui acme` starts it. Nothing in core learns the
//! name.
//!
//! # The contract a client implements
//!
//! Two environment variables, always exported, whatever the table says:
//! `ORRERY_ENDPOINT` and `ORRERY_SESSION`. The endpoint is the whole contract —
//! the same variable a person exports by hand to run their own client against
//! `orrery serve`. A table cannot shadow either: [`spawn`] sets them last.
//!
//! # Only two placeholders, and never a shell
//!
//! `{endpoint}` and `{session}` expand inside `args` and `env`. **Nothing else
//! does.** No `sh -c`, no `%VAR%`, no `$(…)`, no globbing: the command and its
//! arguments go to the operating system as an argv, one element per array
//! entry, so a value containing `; rm -rf /` is one literal argument and not a
//! second command. This matters because a `[ui.<id>]` table is argv built from
//! configuration, and configuration arrives from layers of varying trust —
//! without that rule, "install an extension" would mean "run arbitrary argv"
//! (`19-extension-seams.md`, open question 2).
//!
//! Implementation plan: `harness/docs/plans/19-extension-seams.md` task C.

#![deny(missing_docs)]
#![forbid(unsafe_code)]

mod registry;
mod spawn;
mod spec;

pub use registry::{ClientRegistry, UiTables};
pub use spawn::{ClientError, expand, probe, spawn};
pub use spec::{ClientSpec, Invocation, SpecError};

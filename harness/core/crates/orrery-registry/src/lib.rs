//! The signed registry client: pinning, signature checks, and refusing unpinned
//! extensions under a managed profile.
//!
//! Implementation plan: `harness/docs/plans/15-registry-supply-chain.md`
//!
//! # The registry is a pin list, not a package host
//!
//! Extensions ship on crates.io and npm. What this crate holds is an **index**:
//! names, versions, hashes and signatures, signed as a document by an
//! organisation, so that "these versions, these signatures, nothing else" is a
//! statement the harness can enforce.
//!
//! # Six sources, one of them verified
//!
//! ```text
//! orrery install buildgraph                  a configured signed index (pinned), else
//!                                            Orrery's public list (resolves to a source below)
//! orrery install buildgraph@1.2.0            the same, at a version
//! orrery install github:owner/repo#id@1.0.0  a GitHub repository's release zips
//! orrery install https://…/repo.git          any git URL
//! orrery install npm:@scope/orrery-ext-x     npm
//! orrery install ./path [--link]             a local directory
//! ```
//!
//! **Four of those six bypass the index.** That is a deliberate ergonomic
//! choice, and it is only safe because the boundary is explicit: every
//! non-registry install is recorded `pinned: false` in the supply-chain ledger,
//! with the source named, and managed `unpinned = "refuse"` blocks all four
//! outright. The rule, in one line: **the registry is how you trust an
//! extension; the other sources are how you try one.**
//!
//! # What the registry does not solve
//!
//! An extension's own dependency tree. We pin the extension; its crates.io
//! dependencies are pinned by its lockfile, which nobody here reviews. The wasm
//! sandbox (plan 14) closes that hole; the `native`, `node`, `python` and
//! `process` runtimes do not. Saying so is the threat model; implying otherwise
//! would be the bug.
//!
//! # The admin can make the index, not only read one
//!
//! [`author`] is the other half, added 2026-09-19: an index is created, entries
//! are added by staging the package the way an install will, the document is
//! signed with the ed25519 keys this crate already verifies, and the result is
//! checked back. Without it "an admin pins a version set" meant "somebody hands
//! the admin a file made by a tool that does not exist here". Offline, like
//! everything else in this crate.
//!
//! # The public list, and a signed index fetched (decisions 0065, 0097)
//!
//! [`list`] is Orrery's public extension list: one unsigned JSON file on
//! `kouji-dev/orrery-releases`, whose entries name a source a bare name
//! resolves to. [`remote`] fetches an organisation's **signed** index over
//! HTTPS through a transport the caller supplies (this crate links no TLS
//! stack), checks its signature before parsing, caches it by ETag, and carries
//! its `revoked` list to the load path. [`artifact`] downloads and unpacks a
//! published npm / crates.io version for an install.
//!
//! # Nothing executes before its signature is verified
//!
//! Fetching a crate is a download, not a `cargo install`: no build script and no
//! install hook runs before verification, and the type system is what enforces
//! it — see [`fetch`].

#![deny(missing_docs)]
#![forbid(unsafe_code)]

pub mod artifact;
pub mod author;
pub mod browse;
pub mod diff;
pub mod error;
pub mod fetch;
pub mod github;
pub mod index;
pub mod install;
pub mod list;
pub mod local;
pub mod pin;
pub mod remote;
pub mod source;
pub mod verify;
pub mod zipname;

pub use artifact::{Hosts, HttpFetcher, stage_published, unpack_tar, unpack_tgz, unpack_zip};
pub use author::{
    Signed, entry_from_fetch, generate_seed, new_index, sign_index, signature_path, write_signed,
};
pub use diff::{
    Approval, Decision, GrantDiff, GrantRow, RowState, granted_wants, record_of, recorded_wants,
    within_record,
};
pub use error::RegistryError;
pub use fetch::{DirFetcher, NoHooks, PackageFetcher, PackageHooks, Verified, tree_sha256};
pub use github::{GitHub, GitHubHttp};
pub use index::{Entry, EntrySource, Index, Revoked, SCHEMA, Timestamp};
pub use list::{List, Listed, PUBLIC_LIST, fetch_list, is_list};
pub use remote::{
    Chosen, Fetched, Http, PUBLIC_INDEX, Reply, UserRegistry, choose_index, fetch_index,
    revoked_refusal, write_revoked,
};
// Re-exported so a caller can spell a pinned version without taking `semver`
// itself: an exact version is part of this crate's vocabulary.
pub use install::{
    Consent, InstallOptions, InstallRecord, InstallStep, Installer, Layout, Target, failed_claims,
    is_remote, remove,
};
pub use pin::{
    ManagedRegistry, PinDecision, RECEIPTS_DIR, SupplyChainLedger, SupplyChainRecord, Unpinned,
    UnpinnedReason, load_refusal, load_refusal_at, receipt_beside,
};
pub use semver::Version;
pub use source::{
    GitRef, GitRunner, HOSTS, ResolverRef, Source, SourceRegistry, SourceResolver, SystemGit,
};
pub use verify::{Keyring, PublicKey};

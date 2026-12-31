//! The extension-facing API: manifest, instance, tool definitions, call context, and the mock broker extension authors test against.
//!
//! This is the crate a community extension depends on, and the reason it is
//! published: an author writes a tool, tests it against the mock broker, sees
//! the ledger a real session would show them, and never links the harness.
//!
//! # The field list is the design rule
//!
//! If a subsystem can be replaced, it is a field on [`Provides`]. If it is not a
//! field, it is ours and it is not replaceable. The loop is not a field.
//!
//! # What is here and what is not
//!
//! - [`manifest`] — the contract, in TOML and in memory.
//! - [`instance`] — generation ids and the state machine, the runtime half.
//! - [`tool`] — what a tool declares, and the trait a compiled-in one implements.
//! - [`ctx`] — what a call gets: a ceiling, a cancel token, the broker, `ctx.ui`.
//! - [`sink`] — the other nine core-surface builders on `ctx.ui`, so every
//!   surface in the vocabulary is reachable from the published crate.
//! - [`broker`] — the only door out of an extension. Implemented in plan 07.
//! - [`creds`] — the `creds` grant as a store, shared by every provider.
//! - [`ledger`] — what loaded, degraded, failed or was skipped.
//! - [`testing`] — the harness `orrery ext test` runs.
//! - [`offer`] — what an extension registers at runtime: state, actions,
//!   commands, each with a disposer (decision 0010).
//! - [`wire`] — the method names and shapes a process extension and its host
//!   exchange over JSON-RPC.
//! - [`intercept`] — the points a process may intercept, and how it declares
//!   an interceptor (decision 0081).
//! - [`hooks`] — interceptors, context builders and sections, memory,
//!   compactors, tool selectors and MCP connectors an extension answers.
//! - [`facades`] — the host services an extension asks for: run, model,
//!   session, tools, UI, timers.
//! - [`context`] — the context a pass sends, as a builder sees and edits it
//!   (decision 0080).
//! - [`view`] — binding loop events to surfaces: what an extension contributes
//!   a *view* with, as [`tool`] is what it contributes a *tool* with.
//!
//! The `ExtensionHost` trait and the instance table are **not** here: they name
//! runtimes, spawn children and hold an `Arc<dyn>` per instance, none of which a
//! published extension should have to compile. They live in `orrery-host`.
//!
//! Implementation plan: `harness/docs/plans/06-extension-host.md`

#![deny(missing_docs)]
#![forbid(unsafe_code)]

pub mod action;
pub mod allowlist;
pub mod broker;
pub mod client;
pub mod context;
pub mod creds;
pub mod ctx;
pub mod def;
pub mod elements;
pub mod endpoint;
pub mod error;
pub mod events;
pub mod facades;
pub mod hooks;
pub mod instance;
pub mod intercept;
pub mod ledger;
pub mod lifecycle;
pub mod manifest;
pub mod offer;
pub mod proc;
pub mod runtime;
pub mod sink;
pub mod testing;
pub mod tool;
pub mod view;
pub mod wire;
pub mod workflow;

pub use action::{ActionDescriptor, ActionField, FieldKind};
pub use broker::{
    BrokerError, BrokerFacade, BrokerResult, BrokerSource, ByteStream, CheckAction, CheckVerdict,
    CredUse, DeniesEverything, FetchStream, Granted, ListEntry, ListRequest, Listing, NetRequest,
    NetResponse, ReadChunk, ReadRequest, SharedBroker, SpawnOutput, SpawnRequest, WriteRequest,
    shell_program,
};
pub use context::{ContextEdit, ContextPass, ContextSectionDecl, ContextView, EntryId, EntryRef};
pub use creds::{BrokerCredStore, CredStore, EnvCredStore, MemoryCredStore};
pub use ctx::{
    CallCtx, SharedSurfaces, SurfaceEmit, SurfaceLog, SurfaceSink, SurfaceSource, ToolBudget,
};
pub use error::HostError;
pub use facades::{ModelFacade, RunFacade, SessionFacade, TimerFacade, ToolsFacade, UiFacade};
pub use hooks::{
    CompactorHandler, ContextBuilderHandler, ContextSectionHandler, Interceptor,
    InterceptorHandler, McpConnectorHandler, MemoryHandler, ToolSelectorHandler,
};
pub use instance::{Generation, InstanceState};
pub use intercept::{
    ContextBuild, InterceptFilter, InterceptMode, InterceptRule, MemoryRecall, ProviderBefore,
    RequestOptions, ToolAfter, ToolBefore, ToolCallPayload, ToolSettled, WirePhase,
};
pub use ledger::Ledger;
pub use manifest::{
    APP_MENUS, ActionDecl, ActionWhen, AnswerKeys, ApiVersion, ClientDecl, ClientGrant, ClientRole,
    ElementDecl, ExtensionListing, ExtensionManifest, Grants, Kinds, LauncherAnswers, LauncherDecl,
    ManifestError, MenuDecl, OLDEST_API_MAJOR, PaneDecl, PaneOnce, PlacementDecl, ProcessSpec,
    Provides, Requirement, RuntimeKind, SUPPORTED_API_MAJOR, SingletonSlot, SurfaceDecl, ViewDecl,
    ViewHeight, ViewLang, ViewPlace, file_ending, removed_ui_key,
};
pub use sink::SurfaceBuilders;
pub use tool::{NativeExtension, ToolDef};
pub use view::{
    EventKind, LoopEvent, Placed, Placement, Predicate, ProfileError, ViewBinding, ViewRegistry,
    floor, floor_kinds,
};

//! The manifest: TOML on disk, [`ExtensionManifest`] in memory.
//!
//! This is *the* contract. Nothing outside it is available to an extension at
//! runtime, and nothing outside it is promised to one. Translation #10 in the
//! plan is the reason the deserialise target and the runtime handle are two
//! different types: what TOML can express and what the host holds are not the
//! same shape, and collapsing them would mean either a `Deserialize` impl on a
//! type holding an `Arc<dyn ExtensionHost>` or a manifest that cannot describe
//! itself.

use std::collections::BTreeMap;
use std::path::Path;

use orrery_proto::{Aspect, Capability, Contribution, ContributionKind, ExtId, LoadStage};

use crate::broker::aspect_name;
use serde::{Deserialize, Serialize};
use serde_json::Value;

/// The major of the extension API this build implements.
///
/// `orrery-ext/2` removed `orrery/1` (decision 0122 §8). A `/1` manifest
/// still loads when it uses none of what was removed ([`removed_ui_key`]);
/// any other major is refused at [`LoadStage::Manifest`]: loading it half-way
/// and discovering the mismatch at the first call would put the failure
/// somewhere a person cannot act on it.
pub const SUPPORTED_API_MAJOR: u64 = 2;

/// The oldest major this build still loads.
pub const OLDEST_API_MAJOR: u64 = 1;

/// `orrery-ext/<major>`.
///
/// Only the major is on the wire. A minor would imply that an extension can
/// declare which *additions* it needs, and additions are exactly what the
/// non-exhaustive types in `orrery-proto` make safe without a version.
#[derive(Copy, Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct ApiVersion {
    /// The major.
    pub major: u64,
}

impl ApiVersion {
    /// The version this build implements.
    #[must_use]
    pub const fn current() -> Self {
        Self {
            major: SUPPORTED_API_MAJOR,
        }
    }

    /// Whether this build can load an extension written against this version.
    #[must_use]
    pub const fn is_supported(self) -> bool {
        self.major >= OLDEST_API_MAJOR && self.major <= SUPPORTED_API_MAJOR
    }
}

impl std::fmt::Display for ApiVersion {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "orrery-ext/{}", self.major)
    }
}

impl std::str::FromStr for ApiVersion {
    type Err = ();

    fn from_str(s: &str) -> Result<Self, ()> {
        let major = s.strip_prefix("orrery-ext/").ok_or(())?;
        major.parse().map(|major| Self { major }).map_err(|_| ())
    }
}

impl Serialize for ApiVersion {
    fn serialize<S: serde::Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        s.collect_str(self)
    }
}

impl<'de> Deserialize<'de> for ApiVersion {
    fn deserialize<D: serde::Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        use serde::de::Error as _;
        let raw = String::deserialize(d)?;
        raw.parse().map_err(|()| {
            D::Error::custom(format!(
                "`{raw}` is not an api version: expected `orrery-ext/<major>`"
            ))
        })
    }
}

/// How an extension's code is reached.
///
/// `native` is not a cheat (translation #14): a first-party crate compiled in
/// behind a cargo feature takes the same manifest, the same dispatch and the
/// same ledger as anything else. The only thing it is missing is the process
/// boundary, and that is stated rather than hidden.
///
/// # Why [`Custom`](RuntimeKind::Custom), and why no version bump
///
/// The five named variants were the whole list, which meant a Deno, Ruby or
/// JVM extension host could not exist without editing this file — and a person
/// outside this repository cannot edit this file. `runtime = "deno"` now parses
/// to `Custom("deno")` and the *registry* decides whether anything can run it,
/// which is the only place that question has an honest answer.
///
/// The API major stays `orrery-ext/1`. Nothing an extension writes changes
/// meaning: every string that parsed before parses to the same variant, and the
/// strings that used to be a load error are now a lookup that may come up
/// empty. Task D of `19-extension-seams.md`.
///
/// Serde is hand-written over [`Display`](std::fmt::Display) and
/// [`FromStr`](std::str::FromStr), the same idiom [`ApiVersion`] uses, because
/// a derive cannot express "these five names, or any other name" in one string.
#[non_exhaustive]
#[derive(Clone, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum RuntimeKind {
    /// Compiled into the harness behind a cargo feature.
    #[default]
    Native,
    /// A wasm component. Plan 14.
    Wasm,
    /// `node`, JSON-RPC over stdio, the SDK on the far side.
    Node,
    /// `python`, same RPC path.
    Python,
    /// Any other child process that speaks the protocol, started by the
    /// manifest's `[process]` table.
    Process,
    /// `runtime = "none"`: a declared extension, with no process and no code
    /// (decision 0124). It may provide only what the host draws or runs
    /// itself: surfaces (`[surface.<id>]`), placements, keys, elements and
    /// skills.
    Declared,
    /// A runtime this build has never heard of, named by whoever registered it.
    ///
    /// Holding the name is all core does. Whether there is a
    /// [`RuntimeDef`](crate::runtime::RuntimeDef) behind it is a question for
    /// the registry, asked at load time, and answered in the ledger.
    Custom(String),
}

impl std::fmt::Display for RuntimeKind {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(match self {
            RuntimeKind::Native => "native",
            RuntimeKind::Wasm => "wasm",
            RuntimeKind::Node => "node",
            RuntimeKind::Python => "python",
            RuntimeKind::Process => "process",
            RuntimeKind::Declared => "none",
            RuntimeKind::Custom(name) => name.as_str(),
        })
    }
}

impl std::str::FromStr for RuntimeKind {
    type Err = ();

    /// Every non-empty name is a runtime. The five this build knows by heart
    /// resolve to their variants; anything else is a [`Custom`](RuntimeKind::Custom)
    /// the registry is asked about later.
    fn from_str(s: &str) -> Result<Self, ()> {
        Ok(match s {
            "" => return Err(()),
            "native" => RuntimeKind::Native,
            "wasm" => RuntimeKind::Wasm,
            "node" => RuntimeKind::Node,
            "python" => RuntimeKind::Python,
            "process" => RuntimeKind::Process,
            "none" => RuntimeKind::Declared,
            other => RuntimeKind::Custom(other.to_owned()),
        })
    }
}

impl Serialize for RuntimeKind {
    fn serialize<S: serde::Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        s.collect_str(self)
    }
}

impl<'de> Deserialize<'de> for RuntimeKind {
    fn deserialize<D: serde::Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        use serde::de::Error as _;
        let raw = String::deserialize(d)?;
        raw.parse()
            .map_err(|()| D::Error::custom("a runtime name may not be empty"))
    }
}

/// The `[process]` table: how to start a child-process extension.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ProcessSpec {
    /// The program, relative to the extension's directory or on `PATH`.
    pub command: String,
    /// Its arguments.
    #[serde(default)]
    pub args: Vec<String>,
    /// The protocol it speaks. Only `orrery-ext/<major>` is understood.
    #[serde(default = "ApiVersion::current")]
    pub protocol: ApiVersion,
    /// Extra environment, added on top of an allowlisted environment; nothing
    /// else is inherited from the host (decision 0066 §5).
    #[serde(default)]
    pub env: BTreeMap<String, String>,
    /// How the host and the process talk (decision 0066 §4). Absent is
    /// [`Channel::Stdio`], so no manifest written before it changes meaning
    /// (invariant 10).
    #[serde(default, skip_serializing_if = "Channel::is_stdio")]
    pub channel: Channel,
    /// Tools whose call is safe to repeat: a call cut short by a crash is
    /// made again once the process is back (decision 0066 §2). A write never
    /// belongs here. Absent: nothing is retried.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub repeatable: Vec<String>,
    /// Whether a load may be answered from the offers cache (decision 0066 §8).
    /// `false` for one whose offers read files the cache cannot see: every load
    /// starts it to ask what it offers. Absent: `true`.
    #[serde(default = "cache_offers_default", skip_serializing_if = "is_true")]
    pub cache_offers: bool,
}

fn cache_offers_default() -> bool {
    true
}

fn is_true(value: &bool) -> bool {
    *value
}

/// `[process] channel`: the connection a child extension speaks the protocol on.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Channel {
    /// The child's stdin and stdout. What every manifest meant before channels.
    #[default]
    Stdio,
    /// A per-spawn named pipe (Windows) or Unix socket, proved by a one-time
    /// token in `ext/hello`. The child's stdout is then its own, for logs.
    Pipe,
}

impl Channel {
    /// Whether this is the default, [`Channel::Stdio`].
    #[must_use]
    pub fn is_stdio(&self) -> bool {
        *self == Channel::Stdio
    }
}

/// What a `[requires]` entry may say.
///
/// `net = false` asks for nothing; `net = true` asks for the unqualified
/// aspect; a list asks for exactly those names or patterns. The bool form is
/// what stops a manifest having to write `net = ["*"]` and meaning something
/// subtly different from an empty scope.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(untagged)]
pub enum Requirement {
    /// The whole aspect, or none of it.
    Unqualified(bool),
    /// These names or patterns.
    Scoped(Vec<String>),
}

impl Requirement {
    /// The capability this asks for, or `None` when it asks for nothing.
    #[must_use]
    pub fn capability(&self, aspect: Aspect) -> Option<Capability> {
        match self {
            Requirement::Unqualified(false) => None,
            Requirement::Unqualified(true) => Some(Capability::all(aspect)),
            Requirement::Scoped(scope) if scope.is_empty() => None,
            Requirement::Scoped(scope) => Some(Capability::scoped(aspect, scope.clone())),
        }
    }
}

/// Generate [`Provides`] and its contribution mapping from one list.
///
/// The TypeScript original used `keyof ExtensionDefinition` so the two could
/// not drift. Rust has no `keyof`, and a `derive` would need a second crate on
/// the dependency graph of a *published* API crate for what is, in the end, one
/// list written once. So: one macro invocation, one list, both halves generated
/// from it. Adding a field without saying what it contributes does not compile.
macro_rules! provides {
    (
        collections { $( $cname:ident : $ckind:expr ),* $(,)? }
        singletons  { $( $sname:ident : $skind:expr ),* $(,)? }
        declared    { $( $dname:ident : $dty:ty ),* $(,)? }
        tables      { $( $tname:ident : $tty:ty ),* $(,)? }
    ) => {
        /// What an extension says it brings.
        ///
        /// Mirrors the extension definition field list exactly. Collections
        /// merge across extensions; singletons resolve by layer precedence and
        /// the loser is named in the ledger.
        #[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
        #[serde(deny_unknown_fields)]
        pub struct Provides {
            $(
                #[doc = concat!("The `", stringify!($cname), "` this extension contributes.")]
                #[serde(default, skip_serializing_if = "Vec::is_empty")]
                pub $cname: Vec<String>,
            )*
            $(
                #[doc = concat!("The `", stringify!($sname), "` this extension claims, if any.")]
                #[serde(default, skip_serializing_if = "Option::is_none")]
                pub $sname: Option<String>,
            )*
            $(
                #[doc = concat!("The `", stringify!($dname), "` this extension declares, each a table.")]
                #[serde(default, skip_serializing_if = "Vec::is_empty")]
                pub $dname: Vec<$dty>,
            )*
            $(
                #[doc = concat!("The `", stringify!($tname), "` this extension declares, by name: `[provides.", stringify!($tname), ".<name>]`.")]
                #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
                pub $tname: BTreeMap<String, $tty>,
            )*
        }

        impl Provides {
            /// Everything this manifest promises, as ledger entries.
            ///
            /// A field whose kind is `None` has no [`ContributionKind`] in
            /// `orrery-proto` yet — see the crate-level note. It still parses
            /// and is still held; it is simply not reportable until the wire
            /// type grows a variant for it.
            #[must_use]
            pub fn contributions(&self) -> Vec<Contribution> {
                let mut out = Vec::new();
                $(
                    if let Some(kind) = $ckind {
                        for name in &self.$cname {
                            out.push(Contribution { kind, name: name.clone() });
                        }
                    }
                )*
                $(
                    if let (Some(kind), Some(name)) = ($skind, self.$sname.as_ref()) {
                        out.push(Contribution { kind, name: name.clone() });
                    }
                )*
                out
            }

            /// Whether this manifest promises anything at all.
            #[must_use]
            pub fn is_empty(&self) -> bool {
                $( self.$cname.is_empty() && )* $( self.$sname.is_none() && )* $( self.$dname.is_empty() && )* $( self.$tname.is_empty() && )* true
            }

            /// The singleton slots this manifest claims.
            #[must_use]
            pub fn singletons(&self) -> Vec<SingletonSlot> {
                let mut out = Vec::new();
                $(
                    if self.$sname.is_some() {
                        out.push(SingletonSlot::$sname);
                    }
                )*
                out
            }

            /// What this manifest called the thing it put in a slot.
            #[must_use]
            pub fn singleton_name(&self, slot: SingletonSlot) -> Option<&str> {
                match slot {
                    $( SingletonSlot::$sname => self.$sname.as_deref(), )*
                }
            }
        }

        /// The slots exactly one extension may hold.
        #[non_exhaustive]
        #[derive(Copy, Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
        #[allow(non_camel_case_types)]
        pub enum SingletonSlot {
            $(
                #[doc = concat!("The `", stringify!($sname), "` slot.")]
                $sname,
            )*
        }

        impl SingletonSlot {
            /// What a contribution to this slot is reported as, when the wire
            /// type has a kind for it.
            #[must_use]
            pub const fn kind(self) -> Option<ContributionKind> {
                match self { $( SingletonSlot::$sname => $skind, )* }
            }

            /// Every slot there is.
            #[must_use]
            pub const fn all() -> &'static [SingletonSlot] {
                &[ $( SingletonSlot::$sname, )* ]
            }
        }

        impl std::fmt::Display for SingletonSlot {
            fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
                f.write_str(match self { $( SingletonSlot::$sname => stringify!($sname), )* })
            }
        }
    };
}

provides! {
    collections {
        tools:        Some(ContributionKind::Tool),
        providers:    Some(ContributionKind::Provider),
        agents:       Some(ContributionKind::Agent),
        workflows:    Some(ContributionKind::Workflow),
        interceptors: Some(ContributionKind::Interceptor),
        lifecycle:    Some(ContributionKind::Lifecycle),
        graders:      Some(ContributionKind::Grader),
        commands:     Some(ContributionKind::Command),
        views:        Some(ContributionKind::View),
        renderers:    Some(ContributionKind::Renderer),
        skills:       Some(ContributionKind::Skill),
        mcp:          Some(ContributionKind::Mcp),
        // Methods its process serves to its own views (`view.call`, decision
        // 0151): not a tool, so never offered to a model, and no ledger row.
        calls:        None,
    }
    singletons {
        memory:      Some(ContributionKind::Memory),
        session:     Some(ContributionKind::SessionStore),
        permissions: Some(ContributionKind::Permissions),
        router:      Some(ContributionKind::Router),
    }
    // Structured entries, `[[provides.<name>]]`. They have no
    // `ContributionKind` yet: `orrery-proto` gains `Client` and `Element`
    // with the host role (plan 36 task 2), and until then they parse, validate
    // and are held, but are not ledger rows.
    declared {
        clients:  ClientDecl,
        elements: ElementDecl,
        keys:     KeyDecl,
        placements: PlacementDecl,
        launchers: LauncherDecl,
    }
    tables {
        // By launcher id, beside the launchers and not in them: Orrery 0.6.1 and older drop one key they do not know of a
        // table and refuse the manifest over a second, and `ask` is there already.
        accounts: LauncherAccount,
    }
}

/// What a client is for (decision 0040 §2): how a default is chosen without
/// naming one.
#[derive(Copy, Clone, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum ClientRole {
    /// Draws for a person at a terminal.
    Human,
    /// Emits a machine-readable stream.
    Machine,
    /// Neither: chosen only by `--ui` or `[ui] default`.
    Named,
}

impl ClientRole {
    /// Every role, as a manifest spells it.
    pub const ALL: &'static [&'static str] = &["human", "machine", "named"];

    /// The manifest spelling.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            ClientRole::Human => "human",
            ClientRole::Machine => "machine",
            ClientRole::Named => "named",
        }
    }
}

impl std::str::FromStr for ClientRole {
    type Err = ();
    fn from_str(s: &str) -> Result<Self, ()> {
        match s {
            "human" => Ok(ClientRole::Human),
            "machine" => Ok(ClientRole::Machine),
            "named" => Ok(ClientRole::Named),
            _ => Err(()),
        }
    }
}

impl Serialize for ClientRole {
    fn serialize<S: serde::Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        s.serialize_str(self.as_str())
    }
}

impl<'de> Deserialize<'de> for ClientRole {
    fn deserialize<D: serde::Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        use serde::de::Error as _;
        let raw = String::deserialize(d)?;
        raw.parse().map_err(|()| {
            D::Error::custom(format!(
                "role `{raw}` is not one of {}",
                ClientRole::ALL.join(", ")
            ))
        })
    }
}

/// One `[[provides.clients]]` entry (decision 0037 §1).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ClientDecl {
    /// The id `--ui` and `[ui] default` name it by.
    pub id: String,
    /// What to call it in help and errors. The id, when unset.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub label: Option<String>,
    /// What it is for.
    pub role: ClientRole,
    /// What to run, relative to the extension's directory.
    pub entry: String,
    /// Every element id it draws, the required-to-run set included
    /// (decisions 0039 §3, 0040 §4-5). What it lacks falls back and is reported.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub draws: Vec<String>,
    /// A directory of conformance fixtures, relative to the extension's
    /// directory: one `<element>.json` per element it claims. `orrery install`
    /// starts the client in **probe mode** (`ORRERY_CONFORMANCE=1`) and hands it
    /// each case; a claim it cannot draw counts as not drawn (decisions 0039 §5,
    /// 0040 §5). Absent: the claims are taken on trust, as first-party clients'
    /// are (their own suites prove them).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub fixtures: Option<String>,
}

impl ClientDecl {
    /// What to call it.
    #[must_use]
    pub fn label(&self) -> &str {
        self.label.as_deref().unwrap_or(&self.id)
    }
}

/// One `[[provides.elements]]` entry (decision 0039 §1).
///
/// The fallback is **data**: the id of a core element every client draws,
/// which the host sends to a client that does not draw this one.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ElementDecl {
    /// The element's id, namespaced by convention (`acme.card`).
    pub id: String,
    /// A JSON schema for its props, relative to the extension's directory.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub props: Option<String>,
    /// The core element id a client that cannot draw this one is sent.
    pub fallback: String,
    /// The conformance fixture, relative to the extension's directory.
    pub fixture: String,
}

/// `[[provides.keys]]`: a key that runs a command (decision 0083 §4). The
/// command is a tool's command (decision 0020), written without the slash.
/// Esc, ^C, ^D, Enter and Tab are the host's: a manifest binding one is
/// refused, naming the key. `[keys]` in config overrides it.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct KeyDecl {
    /// The key as written: `ctrl+g`, `f5`, `alt+r`.
    pub key: String,
    /// The command it runs: `git.status`.
    pub command: String,
}

/// `[[provides.placements]]`: a surface the host draws at once, in its loading
/// state, before the extension is up; the extension fills it with `ui/show`
/// and the same id after `ext/load` (decision 0088 §5).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PlacementDecl {
    /// The id `ui/show` fills it by.
    pub id: String,
    /// Where it goes: `band`, `pane.left`, `pane.right` or `footer`.
    pub placement: crate::Placement,
    /// The label drawn while it loads, and above it after.
    pub title: String,
}

/// `[surface.<id>] path`: a mod, one JSON file in the package (decision 0124 §1).
/// Everything about the surface is in that file; `orrery.toml` only points.
/// A `[surface.<id>]` with `entry` is a view instead: [`ViewDecl`].
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SurfaceDecl {
    /// The JSON file, relative to the package: `./pr_board.json`.
    pub path: String,
}

/// `[surface.<id>] entry`: a view, a JSX module the app runs in its own VM
/// (decision 0142) or a WebAssembly component (decision 0157). Held apart from
/// [`SurfaceDecl`] so everything that loads JSON surfaces (decision 0124) keeps
/// reading only those.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ViewDecl {
    /// The `.jsx`, `.tsx` or `.wasm` file, relative to the package: `views/panel.tsx`.
    pub entry: String,
    /// `[surface.<id>] rust`: the crate folder, relative to the package, that
    /// `orrery ext dev` builds into `entry` (decision 0157 §5). Only with a `.wasm` entry.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub rust: Option<std::path::PathBuf>,
    /// Where the app puts it unless the person's layout says otherwise.
    #[serde(default)]
    pub place: ViewPlace,
    /// What its block's header says; the app's own choice when unset.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub title: Option<String>,
    /// `[surface.<id>] icon`: the icon the app draws beside the title (its tab, its row in the
    /// pane switcher), when one is named. As a pane's `icon`, the name is the app's to resolve.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub icon: Option<String>,
    /// `[surface.<id>] shows`: which sessions it applies to (decision 0164 §6).
    #[serde(default, skip_serializing_if = "ViewShows::is_always")]
    pub shows: ViewShows,
    /// `[surface.<id>] height`: its section's height in the sidebar (decision 0191 §3); `None` is
    /// [`ViewHeight::DEFAULT`] (`height.unwrap_or_default()`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub height: Option<ViewHeight>,
}

/// `[surface.<id>] shows`: when a view's button sits in a session's pane header (decision 0164 §6).
#[derive(Copy, Clone, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ViewShows {
    /// Every session. The default.
    #[default]
    Always,
    /// A session whose directory is in a git repository.
    Repository,
    /// A session made with an agent in Run.
    Agent,
}

impl ViewShows {
    /// Every value, as a manifest spells it.
    pub const ALL: &'static [&'static str] = &["always", "repository", "agent"];

    /// The manifest spelling.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            ViewShows::Always => "always",
            ViewShows::Repository => "repository",
            ViewShows::Agent => "agent",
        }
    }

    fn is_always(&self) -> bool {
        *self == ViewShows::Always
    }
}

/// `[pane.<id>]`: a pane kind an extension declares (decision 0184 §2). The app keeps the tab,
/// the strip and the saving; the `entry` view draws the content.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PaneDecl {
    /// The pane kind: `files` in `[pane.files]`.
    pub id: String,
    /// The `.jsx` or `.tsx` module, relative to the package: `panes/files.tsx`.
    pub entry: String,
    /// The label its tab or header shows.
    pub title: String,
    /// The icon the app draws beside the title, when one is named.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub icon: Option<String>,
    /// `items = true`: the pane holds sub-tabs, and the app draws their strip.
    #[serde(default)]
    pub items: bool,
    /// `once`: most of this kind one tab (or folder) holds. `None` is no limit.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub once: Option<PaneOnce>,
    /// `[opens] <id>`: the endings of the files this pane can show (decision 0212), each a [`file_ending`].
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub opens: Vec<String>,
}

/// `[app.folder]`: a folder of the desktop app that one of its panes fills, full size (decision 0215). Its name is the
/// listing's title and its icon the pane's.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct AppFolder {
    /// The `[pane.<id>]` of this manifest that fills it.
    pub pane: String,
    /// More than one folder may be made.
    #[serde(default)]
    pub many: bool,
}

/// Whether `ending` is how `[opens]` and `[layout.open]` name a kind of file: 1 to 32 small letters, digits, `-`,
/// `_` or `+`, with no dot (`csv`).
///
/// # Errors
///
/// What to write instead.
pub fn file_ending(ending: &str) -> Result<(), String> {
    let ok = (1..=32).contains(&ending.len())
        && ending
            .bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b"-_+".contains(&b));
    ok.then_some(())
        .ok_or_else(|| "write an ending in small letters without dots, like \"csv\"".to_owned())
}

/// `[pane.<id>] once`: `"tab"` (at most one in a tab) or `"folder"` (at most one in a folder).
#[derive(Copy, Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum PaneOnce {
    /// At most one of this kind in a tab.
    Tab,
    /// At most one of this kind in a folder.
    Folder,
}

impl PaneOnce {
    /// Every value, as a manifest spells it.
    pub const ALL: &'static [&'static str] = &["tab", "folder"];
}

/// `[action.<id>]`: a button in a pane's header, or the terminal's (decision 0184 §7).
/// It runs `run`, a command, when pressed.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ActionDecl {
    /// The action id: `commit` in `[action.commit]`.
    pub id: String,
    /// `pane:terminal`, or `pane:<id>` of a pane this manifest declares.
    pub on: String,
    /// The icon its button shows.
    pub icon: String,
    /// The label its button shows.
    pub title: String,
    /// The condition the button is shown under.
    #[serde(default)]
    pub when: ActionWhen,
    /// The command it runs.
    pub run: String,
}

/// `[action.<id>] when`: the condition a button is shown under (decision 0184 §7).
#[derive(Copy, Clone, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum ActionWhen {
    /// Always shown. The default.
    #[default]
    #[serde(rename = "always")]
    Always,
    /// Shown when the session's agent is running.
    #[serde(rename = "session.running")]
    SessionRunning,
    /// Shown when the session is made with an agent.
    #[serde(rename = "session.agent")]
    SessionAgent,
    /// Shown when the session's folder is a git repository.
    #[serde(rename = "folder.repository")]
    FolderRepository,
}

impl ActionWhen {
    /// Every value, as a manifest spells it.
    pub const ALL: &'static [&'static str] = &[
        "always",
        "session.running",
        "session.agent",
        "folder.repository",
    ];
}

/// The app's own menus (decision 0190 §2), as `[[menu]] on` names them. A new app menu gets its name here.
pub const APP_MENUS: &[&str] = &[
    "app.session",
    "app.folder",
    "app.tab",
    "app.pane-tab",
    "app.overflow",
    "app.caret",
];

/// `[[menu]]`: an item an extension adds to menus (decision 0190 §3). The app fills its action's input from the
/// menu's subject; the item sits in the extension's own group at the bottom.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct MenuDecl {
    /// The menus it goes in: names of [`APP_MENUS`], `app.*` (every app menu), or `<extension>.<name>` (a menu a
    /// view published). One name is a list of one.
    pub on: Vec<String>,
    /// Its text.
    pub title: String,
    /// The icon before its text.
    pub icon: String,
    /// The described action it runs, `<extension>.<id>`: one of this manifest's `[action.<id>]`.
    pub action: String,
    /// A fixed condition (a file type, a session's agent), kept as written for the shell to read.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub when: Option<String>,
}

/// What a view's `entry` is written in.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum ViewLang {
    /// A `.jsx` or `.tsx` module, run in a QuickJS VM (decision 0142).
    Jsx,
    /// A `.wasm` component of the `orrery:view` world (decision 0157).
    Wasm,
}

impl ViewDecl {
    /// Whether its entry is JSX or WebAssembly, by its extension.
    #[must_use]
    pub fn lang(&self) -> ViewLang {
        if self.entry.ends_with(".wasm") {
            ViewLang::Wasm
        } else {
            ViewLang::Jsx
        }
    }
}

/// `[surface.<id>] place` (decision 0142 §4).
#[derive(Copy, Clone, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum ViewPlace {
    /// Beside the agent, on the left.
    #[serde(rename = "pane.left")]
    PaneLeft,
    /// Beside the agent, on the right. The default.
    #[default]
    #[serde(rename = "pane.right")]
    PaneRight,
    /// Under the agent.
    #[serde(rename = "below")]
    Below,
    /// Its own tab: a board, a dashboard.
    #[serde(rename = "tab")]
    Tab,
    /// One row over the key bar, as wide as the screen (decision 0160 §6). The extension draws it
    /// all: no header, no frame, no `✕`. Limit: one row, whatever the view draws below it is cut.
    #[serde(rename = "footer")]
    Footer,
    /// Over the workspace when opened with `openTab`, centred, at most 90 by 18 (decision 0160 §7).
    /// Limit: one popup at a time (a second replaces the first); never open at start.
    #[serde(rename = "popup")]
    Popup,
    /// A section at the top of the desktop's sidebar, over the folders and sessions (decision 0191). A client with
    /// no sidebar shows it at `pane.left`.
    #[serde(rename = "sidebar.top")]
    SidebarTop,
    /// A section at the bottom of the desktop's sidebar, under the folders and sessions (decision 0191).
    #[serde(rename = "sidebar.bottom")]
    SidebarBottom,
}

impl ViewPlace {
    /// Every place, as a manifest spells it.
    pub const ALL: &'static [&'static str] = &[
        "pane.left",
        "pane.right",
        "below",
        "tab",
        "footer",
        "popup",
        "sidebar.top",
        "sidebar.bottom",
    ];

    /// The manifest spelling.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            ViewPlace::PaneLeft => "pane.left",
            ViewPlace::PaneRight => "pane.right",
            ViewPlace::Below => "below",
            ViewPlace::Tab => "tab",
            ViewPlace::Footer => "footer",
            ViewPlace::Popup => "popup",
            ViewPlace::SidebarTop => "sidebar.top",
            ViewPlace::SidebarBottom => "sidebar.bottom",
        }
    }
}

/// `[surface.<id>] height` (decision 0191 §3): a sidebar section's set height, a share of the sidebar's (`"30%"`) or
/// pixels (`"240px"`). It applies wherever the view sits in the sidebar, the manifest's place or the person's layout.
/// Limits: a `%` follows the window, a `px` does not; the section never grows past it (the view scrolls its own).
#[derive(Copy, Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(try_from = "String", into = "String")]
pub enum ViewHeight {
    /// A share of the sidebar's height, 1 to 100.
    Percent(u8),
    /// Pixels, 1 to 10000.
    Pixels(u16),
}

impl ViewHeight {
    /// A section with no `height`: a quarter of the sidebar.
    pub const DEFAULT: ViewHeight = ViewHeight::Percent(25);
}

impl Default for ViewHeight {
    fn default() -> Self {
        Self::DEFAULT
    }
}

impl std::fmt::Display for ViewHeight {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            ViewHeight::Percent(n) => write!(f, "{n}%"),
            ViewHeight::Pixels(n) => write!(f, "{n}px"),
        }
    }
}

impl From<ViewHeight> for String {
    fn from(h: ViewHeight) -> String {
        h.to_string()
    }
}

impl TryFrom<String> for ViewHeight {
    type Error = String;
    fn try_from(s: String) -> Result<Self, String> {
        s.parse()
    }
}

impl std::str::FromStr for ViewHeight {
    /// What is wrong and the fix, without the key (the caller names it).
    type Err = String;
    fn from_str(s: &str) -> Result<Self, String> {
        let fix = "write a share of the sidebar from 1% to 100% (\"30%\") or pixels from 1px to 10000px (\"240px\")";
        let t = s.trim();
        let parsed = if let Some(n) = t.strip_suffix('%') {
            n.trim()
                .parse::<u8>()
                .ok()
                .filter(|n| (1..=100).contains(n))
                .map(ViewHeight::Percent)
        } else if let Some(n) = t.strip_suffix("px") {
            n.trim()
                .parse::<u16>()
                .ok()
                .filter(|n| (1..=10_000).contains(n))
                .map(ViewHeight::Pixels)
        } else {
            None
        };
        parsed.ok_or_else(|| format!("\"{s}\" is not a height: {fix}"))
    }
}

impl std::str::FromStr for ViewPlace {
    type Err = ();
    fn from_str(s: &str) -> Result<Self, ()> {
        match s {
            "pane.left" => Ok(ViewPlace::PaneLeft),
            "pane.right" => Ok(ViewPlace::PaneRight),
            "below" => Ok(ViewPlace::Below),
            "tab" => Ok(ViewPlace::Tab),
            "footer" => Ok(ViewPlace::Footer),
            "popup" => Ok(ViewPlace::Popup),
            "sidebar.top" => Ok(ViewPlace::SidebarTop),
            "sidebar.bottom" => Ok(ViewPlace::SidebarBottom),
            _ => Err(()),
        }
    }
}

/// `[[provides.launchers]]`: an agent CLI the desktop app can open in a tab
/// (decision 0148). Data only: the desktop app runs it when the person picks it.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct LauncherDecl {
    /// Its id, unique in the package: `claude`.
    pub id: String,
    /// What New agent calls it: `Claude Code`.
    pub title: String,
    /// The program to run, on `PATH` or relative to the package.
    pub command: String,
    /// Its arguments.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub args: Vec<String>,
    /// The program and arguments run to tell whether it is installed:
    /// `["claude", "--version"]`. Empty: it is taken as installed.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub detect: Vec<String>,
    /// Where to install it from when `detect` fails: an `https://` page.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub install: Option<String>,
    /// How the desktop app reads what it is doing (decision 0151): `bell`, `osc` (the
    /// default when unset) or `hooks`. The app passes it to `terminal.open`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub state: Option<orrery_proto::terminal::StateRoute>,
    /// How its CLI reopens a saved session (decision 0159 §5): arguments added
    /// after `args`, with `{session}` replaced by the session's id:
    /// `["--resume", "{session}"]`. Empty: a saved agent opens fresh.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub resume: Vec<String>,
    /// The arguments, added after `args`, that pick up its last conversation in
    /// the directory (decision 0167): `["--continue"]`. Empty: no Continue.
    #[serde(default, rename = "continue", skip_serializing_if = "Vec::is_empty")]
    pub continue_args: Vec<String>,
    /// Its icon where a list has no room for its title:
    /// one character, the nearest to its logo, like `✻`. Unset: the first
    /// letter of `title`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub glyph: Option<String>,
    /// The glyph's colour, its brand's: `#rrggbb`. Unset: the text's colour.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub color: Option<String>,
    /// The model ids its CLI takes, offered by New agent: `["opus", "sonnet"]`.
    /// None picked: nothing is added and the CLI uses its own default.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub models: Vec<String>,
    /// The arguments added after `args` when a model is picked, `{model}`
    /// replaced by its id: `["--model", "{model}"]`. Set with `models`.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub model: Vec<String>,
    /// The effort levels its CLI takes: `["low", "medium", "high"]`.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub efforts: Vec<String>,
    /// The arguments added after the model's when an effort is picked,
    /// `{effort}` replaced: `["--effort", "{effort}"]`. Set with `efforts`.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub effort: Vec<String>,
    /// The keys that answer what its CLI asks, typed into its terminal from the
    /// desktop app's Needs you (decision 0173): `answers = { permission = { allow = "1",
    /// deny = "\u001b" } }`. Unset: answered in the conversation only.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub answers: Option<LauncherAnswers>,
    /// Variables its CLI is started with (decision 0205): `env = { PI_PROGRAM_STATUS =
    /// "1" }`. Never `PATH` nor `ORRERY_*`, which the node sets itself.
    #[serde(default, skip_serializing_if = "std::collections::BTreeMap::is_empty")]
    pub env: std::collections::BTreeMap<String, String>,
    /// How its CLI answers one question of the app with every tool off (decision 0213). Unset: it is never asked.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ask: Option<LauncherAsk>,
    /// How its CLI runs on another account of the person, from `[provides.accounts.<its id>]`. Unset: it has one account,
    /// and nothing offers a second.
    #[serde(skip)]
    pub account: Option<LauncherAccount>,
}

/// `[provides.accounts.<launcher>]`: for a CLI that keeps its sign-in in a folder, how it is given another folder. The
/// accounts are the person's own; this names none.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct LauncherAccount {
    /// The variable that moves its folder, the sign-in included: `CLAUDE_CONFIG_DIR`.
    pub folder: String,
    /// Where the folder is without the variable: `~/.claude`.
    pub usual: String,
    /// The arguments that tell whether it is signed in, by exit code 0: `["auth", "status"]`. It must cost nothing and
    /// change nothing. Empty: nobody knows before it runs.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub ready: Vec<String>,
    /// What `ready` prints when it is signed out, as spaces apart: `"Not logged in"`. Any other failure of it is no answer, so
    /// a program that lacks the command never passes for one that is signed out. Goes with `ready`.
    #[serde(
        default,
        rename = "signed-out",
        skip_serializing_if = "String::is_empty"
    )]
    pub signed_out: String,
    /// The variables that would win over the folder, taken away on an added account: `["ANTHROPIC_API_KEY"]`.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub unset: Vec<String>,
    /// For a CLI whose sign-in does not move with its folder: the variable it reads a key from. Each added account then
    /// says where its key comes from, and a session on it gets that key here: `COPILOT_GITHUB_TOKEN`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub key: Option<String>,
    /// What the person could type for the source of that key, shown in the empty field: `"gh auth token --user NAME"`.
    /// One line of at most [`KEY_EXAMPLE_MAX`] characters. Goes with `key`.
    #[serde(
        default,
        rename = "key-example",
        skip_serializing_if = "Option::is_none"
    )]
    pub key_example: Option<String>,
}

/// The longest [`LauncherAccount::key_example`], in characters.
pub const KEY_EXAMPLE_MAX: usize = 80;

/// `[provides.launchers.ask]`: one question, text in and text out. The program is always the launcher's own `command`:
/// this adds arguments only, and the question itself goes in on standard input, never on the command line.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct LauncherAsk {
    /// The arguments of a question, in place of the launcher's own `args` (its hooks must not run). The launcher's
    /// `model` and `effort` are added after.
    #[serde(default)]
    pub args: Vec<String>,
    /// Where the app's own fixed instruction goes, `{system}` replaced: `["--system-prompt", "{system}"]`. Empty: it is
    /// put first on standard input.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub system: Vec<String>,
    /// What its standard output is.
    #[serde(default)]
    pub format: AskFormat,
    /// With `json`: the JSON pointer (RFC 6901) to the answer.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub text: Option<String>,
    /// With `json`: the pointer to a true or false that says the answer is an error. Read before `text`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
    /// With `json`: the pointers to what the question used.
    #[serde(default)]
    pub usage: AskUsage,
    /// The arguments that tell whether it is signed in, by exit code 0: `["auth", "status"]`. Empty: taken as signed in.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub ready: Vec<String>,
    /// The company the text goes to, shown before the first use: `Anthropic`.
    #[serde(default, rename = "sends-to")]
    pub sends_to: String,
    /// Variables for a question only, on top of the app's environment. The launcher's own `env` is not added.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub env: BTreeMap<String, String>,
    /// The model and the effort proposed for each kind of work.
    #[serde(default)]
    pub tiers: AskTiers,
}

/// `[provides.launchers.ask] format`.
#[derive(Copy, Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum AskFormat {
    /// Standard output is the answer. The default.
    #[default]
    Text,
    /// Standard output is one JSON object, read by the pointers.
    Json,
}

/// `[provides.launchers.ask] usage`: JSON pointers to numbers, each optional. The three input counts do not overlap.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct AskUsage {
    /// Input tokens read fresh.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub input: Option<String>,
    /// Output tokens.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub output: Option<String>,
    /// Input tokens read from the cache.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cached: Option<String>,
    /// Input tokens written to the cache.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub written: Option<String>,
    /// The CLI's own price, in US dollars.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cost: Option<String>,
}

/// `[provides.launchers.ask] tiers`: simple work (a line for a session) and hard work.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct AskTiers {
    /// Simple work.
    #[serde(default)]
    pub simple: AskTier,
    /// Hard work.
    #[serde(default)]
    pub intelligent: AskTier,
}

/// One tier: one of the launcher's `models` and one of its `efforts`. Unset: the CLI's own default.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct AskTier {
    /// The model.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub model: Option<String>,
    /// The effort.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub effort: Option<String>,
}

/// A launcher's `answers`: by what is asked.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct LauncherAnswers {
    /// A permission prompt.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub permission: Option<AnswerKeys>,
}

/// The keys that answer one question, typed as written: 1 to 16 bytes each.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct AnswerKeys {
    /// Allow.
    #[serde(default)]
    pub allow: String,
    /// Deny.
    #[serde(default)]
    pub deny: String,
}

/// The two groups of the extension list (decision 0144), derived from what a
/// manifest provides and never declared. Both can be set, or neither (a client,
/// a hidden program).
#[derive(Copy, Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Kinds {
    /// A view, or a launcher: it works in the desktop app, for every agent.
    pub workspace: bool,
    /// Tools, providers, agents and the rest: only Orrery's own agent uses it.
    pub agent: bool,
}

impl Kinds {
    /// What every list says of the Workspace group (decision 0144 §2).
    pub const WORKSPACE_SENTENCE: &'static str = "Works with every agent";
    /// What every list says of the Orrery agent group (decision 0144 §2).
    pub const AGENT_SENTENCE: &'static str =
        "Only for Orrery's own agent. Does nothing for the other agents in your tabs.";

    /// The groups set, as `extensions.json` spells them: `workspace`, `agent`.
    #[must_use]
    pub fn names(self) -> Vec<&'static str> {
        [("workspace", self.workspace), ("agent", self.agent)]
            .into_iter()
            .filter_map(|(n, on)| on.then_some(n))
            .collect()
    }
}

/// What `orrery-ext/1` took and `orrery-ext/2` removed with `orrery/1`
/// (decision 0122 §8): the manifest key, what replaces it, the docs page.
const REMOVED_UI_KEYS: &[(&str, &str)] = &[
    (
        "[[provides.components]]",
        "a surface is one JSON file now: `[surface.<id>] path = \"./<id>.json\"`",
    ),
    (
        "[provides.actions]",
        "a button's action is an A2UI event in the surface's JSON file (`prompt.send`, `prompt.stage`, `state.set`, …)",
    ),
    (
        "`component` on [[provides.placements]]",
        "put `place` in the surface's JSON file: `[surface.<id>] path`",
    ),
    (
        "`data` on [[provides.placements]]",
        "read data with a feed in the surface's JSON file (`feeds`, `file` or `http`), or `/host`",
    ),
];

/// The first key of `orrery/1` a manifest table uses, as the refusal:
/// the key, what replaces it and the docs page (decision 0122 §8).
#[must_use]
pub fn removed_ui_key(table: &toml::Table) -> Option<String> {
    let provides = table.get("provides").and_then(toml::Value::as_table);
    let has = |k: &str| provides.is_some_and(|p| p.contains_key(k));
    let placements = provides
        .and_then(|p| p.get("placements"))
        .and_then(toml::Value::as_array);
    let on_placement = |k: &str| {
        placements.is_some_and(|a| {
            a.iter()
                .any(|p| p.as_table().is_some_and(|t| t.contains_key(k)))
        })
    };
    let hit = [
        has("components"),
        has("actions"),
        on_placement("component"),
        on_placement("data"),
    ];
    let i = hit.iter().position(|h| *h)?;
    let (key, fix) = REMOVED_UI_KEYS[i];
    Some(format!(
        "{key} was removed with orrery/1 in orrery-ext/2 (decision 0122): {fix}. See https://getorrery.dev/extend/mods"
    ))
}

/// What a client may be handed (decision 0037 §5).
#[derive(Copy, Clone, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum ClientGrant {
    /// Receives frames and sends intents.
    Draw,
    /// Also answers consent prompts.
    Consent,
    /// Is handed the terminal.
    Tty,
    /// Moves a session to another machine (`session.handoff`, `/handoff`;
    /// platform decision 0014 §6).
    Handoff,
}

impl ClientGrant {
    /// Every grant, as a manifest spells it.
    pub const ALL: &'static [&'static str] = &["draw", "consent", "tty", "handoff"];

    /// The manifest spelling.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            ClientGrant::Draw => "draw",
            ClientGrant::Consent => "consent",
            ClientGrant::Tty => "tty",
            ClientGrant::Handoff => "handoff",
        }
    }
}

impl std::str::FromStr for ClientGrant {
    type Err = ();
    fn from_str(s: &str) -> Result<Self, ()> {
        match s {
            "draw" => Ok(ClientGrant::Draw),
            "consent" => Ok(ClientGrant::Consent),
            "tty" => Ok(ClientGrant::Tty),
            "handoff" => Ok(ClientGrant::Handoff),
            _ => Err(()),
        }
    }
}

/// The `[grants]` table: what the host hands the extension beyond `[requires]`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Grants {
    /// `[grants] client`, in the order written, without duplicates.
    pub client: Vec<ClientGrant>,
}

impl Grants {
    /// Whether a client grant is held.
    #[must_use]
    pub fn has(&self, grant: ClientGrant) -> bool {
        self.client.contains(&grant)
    }
}

/// The optional `[listing]` table: what the extension gallery shows beside the
/// package's own description (decision 0065). Nothing at runtime reads it.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ExtensionListing {
    /// A card image: an `https://` URL, or a path inside the package.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub image: Option<String>,
    /// The project's page, `https://` only.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub homepage: Option<String>,
    /// The name the list shows (`OpenAI-compatible`), when the id title-cased
    /// would read wrong. Rules: [`listing_problems`].
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub title: Option<String>,
    /// One sentence the list shows under the name. Rules: [`listing_problems`].
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub description: Option<String>,
}

/// What is wrong with a list name and description, as the list shows them
/// (`extensions.json`, `/extensions`, the site). Empty when both read well.
///
/// - **Title**: 2 to 32 characters, no full stop at the end.
/// - **Description**: one sentence of 20 to 140 characters, starting with a capital
///   letter or a digit and ending with a full stop; it says what the person gets.
///   No decision or plan numbers, no file paths, no code (backticks), no Markdown
///   links, no "as an Orrery …" filler.
#[must_use]
pub fn listing_problems(title: &str, description: &str) -> Vec<String> {
    let mut out = Vec::new();
    let t = title.trim();
    if !(2..=32).contains(&t.chars().count()) {
        out.push(format!("title `{t}`: 2 to 32 characters"));
    }
    if t.ends_with('.') {
        out.push(format!("title `{t}`: no full stop at the end"));
    }
    let d = description.trim();
    let n = d.chars().count();
    if !(20..=140).contains(&n) {
        out.push(format!(
            "description: 20 to 140 characters, this one has {n}"
        ));
    }
    if !d
        .chars()
        .next()
        .is_some_and(|c| c.is_uppercase() || c.is_ascii_digit())
    {
        out.push("description: start with a capital letter or a digit".to_owned());
    }
    if !d.ends_with('.') {
        out.push("description: end with a full stop".to_owned());
    }
    if d.trim_end_matches('.').contains(". ") {
        out.push("description: one sentence".to_owned());
    }
    let lower = d.to_lowercase();
    let words: Vec<&str> = lower.split(|c: char| !c.is_alphanumeric()).collect();
    let numbered = |word: &str| {
        words
            .windows(2)
            .any(|w| w[0] == word && w[1].chars().all(|c| c.is_ascii_digit()) && !w[1].is_empty())
    };
    if numbered("decision") || numbered("plan") {
        out.push("description: no decision or plan numbers; say what it does".to_owned());
    }
    if d.contains('`') || d.contains("](") {
        out.push("description: plain text, no code or Markdown".to_owned());
    }
    if d.split_whitespace().any(|w| w.matches('/').count() >= 2) {
        out.push("description: no file paths".to_owned());
    }
    if lower.contains("as an orrery") || lower.contains("as a first-party extension") {
        out.push("description: drop the \"as an Orrery …\" filler".to_owned());
    }
    out
}

/// A manifest that is not a manifest.
///
/// Every variant names the file. An extension that does not load is something a
/// person has to be able to go and fix, and "invalid manifest" with no path is
/// not actionable.
#[non_exhaustive]
#[derive(Clone, Debug, thiserror::Error)]
pub enum ManifestError {
    /// The file could not be read.
    #[error("{file}: {message}")]
    Unreadable {
        /// Which file.
        file: String,
        /// What the OS said.
        message: String,
    },
    /// The file is not TOML, or not this shape of TOML.
    #[error("{file}: {message}")]
    Syntax {
        /// Which file.
        file: String,
        /// What the parser said.
        message: String,
    },
    /// A required key is absent.
    #[error("{file}: missing `{field}`")]
    MissingField {
        /// Which file.
        file: String,
        /// Which key.
        field: &'static str,
    },
    /// The manifest is written against an API major this build does not
    /// implement.
    #[error(
        "{file}: this extension is written against orrery-ext/{found}, \
         and this build implements orrery-ext/{supported}: {hint}"
    )]
    UnknownApi {
        /// Which file.
        file: String,
        /// What it asked for.
        found: u64,
        /// What there is.
        supported: u64,
        /// What to do: update Orrery (a newer api), or get a build of the
        /// extension for this api (an older one).
        hint: String,
    },
    /// The extension id is not an [`ExtId`].
    #[error("{file}: {message}")]
    BadName {
        /// Which file.
        file: String,
        /// What is wrong with it.
        message: String,
    },
    /// The manifest parses but says something that cannot hold. The message
    /// names the entry and the fix.
    #[error("{file}: {message}")]
    Invalid {
        /// Which file.
        file: String,
        /// What is wrong, and what to write instead.
        message: String,
    },
    /// `runtime = "process"` with no `[process]` table.
    #[error("{file}: `runtime = \"{runtime}\"` needs a [process] table naming the command to run")]
    ProcessSpecMissing {
        /// Which file.
        file: String,
        /// The runtime that needs one.
        runtime: RuntimeKind,
    },
}

impl ManifestError {
    /// How far loading got. Always [`LoadStage::Manifest`] — that is the point
    /// of the type.
    #[must_use]
    pub const fn stage(&self) -> LoadStage {
        LoadStage::Manifest
    }

    /// Which file the problem is in.
    #[must_use]
    pub fn file(&self) -> &str {
        match self {
            ManifestError::Unreadable { file, .. }
            | ManifestError::Syntax { file, .. }
            | ManifestError::MissingField { file, .. }
            | ManifestError::UnknownApi { file, .. }
            | ManifestError::BadName { file, .. }
            | ManifestError::Invalid { file, .. }
            | ManifestError::ProcessSpecMissing { file, .. } => file,
        }
    }
}

/// One extension, as declared.
///
/// # Two spellings, one parser
///
/// The plan writes `api`, `name` and `runtime` inside `[extension]`. The
/// eleven first-party bundles were scaffolded with `api` and `runtime` at the
/// top level and the id spelled `id`. Both are accepted, because a parser that
/// rejected the manifests already in the tree would be a parser nobody could
/// test against the real thing. The `[extension]` spelling is canonical and is
/// what `orrery ext new` writes.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ExtensionManifest {
    /// The API major it is written against.
    pub api: ApiVersion,
    /// Its namespace: the first half of every tool name it contributes.
    pub name: ExtId,
    /// Its own version.
    pub version: semver::Version,
    /// How its code is reached.
    pub runtime: RuntimeKind,
    /// What it promises.
    pub provides: Provides,
    /// `[surface.<id>] path`: its mods, by id (decision 0124).
    pub surfaces: BTreeMap<String, SurfaceDecl>,
    /// `[surface.<id>] entry`: its views, by id (decision 0142).
    pub views: BTreeMap<String, ViewDecl>,
    /// `[pane.<id>]`: its pane kinds, sorted by id (decision 0184 §2).
    pub panes: Vec<PaneDecl>,
    /// `[app.folder]`: the pane that fills a folder of its own in the desktop app (decision 0215).
    pub app_folder: Option<AppFolder>,
    /// `[action.<id>]`: its pane and terminal buttons, sorted by id (decision 0184 §7).
    pub actions: Vec<ActionDecl>,
    /// `[action.<id>]` with no `on`: its described commands, sorted by id, each named `<extension>.<id>` (decision 0186).
    pub described: Vec<crate::action::ActionDescriptor>,
    /// `[[menu]]`: the items it adds to menus, in the manifest's order (decision 0190).
    pub menus: Vec<MenuDecl>,
    /// What it asks for, by aspect.
    pub requires: BTreeMap<Aspect, Requirement>,
    /// The domains a credential may sign a request to, by name, as
    /// `creds = [{ name = "openai", domains = ["api.openai.com"] }]` wrote
    /// them. A name written as a plain string is not here: it is bound to the
    /// `net` scope instead ([`ExtensionManifest::cred_refusal`]).
    pub cred_domains: BTreeMap<String, Vec<String>>,
    /// How to start it, for a child-process runtime.
    pub process: Option<ProcessSpec>,
    /// What it is handed beyond `requires`: `[grants] client`.
    pub grants: Grants,
    /// What the gallery shows: `[listing]` (decision 0065).
    pub listing: ExtensionListing,
    /// `[extension] resident`: the supervisor never parks it (decision 0089).
    pub resident: bool,
    /// `[extension] hidden`: never listed, shown or suggested; installed only
    /// by name (decision 0104 §4).
    pub hidden: bool,
    /// `[lang.<name>]`, by name (decision 0098 §1). Empty for a manifest with
    /// one top-level `runtime`.
    pub langs: BTreeMap<String, Lang>,
    /// `[settings]`: each key it may keep in `[extensions.<id>]` of
    /// `config.toml`, with the values the host lets it write there:
    /// `list = ["tree", "flat"]`.
    pub settings: BTreeMap<String, Vec<String>>,
    /// `[pack] exclude`: what `orrery ext pack` leaves out, as written; each is
    /// checked by [`path_problem`] and compiles. Matched by [`Self::pack_filter`].
    pub pack_exclude: Vec<String>,
    /// Keys this build does not know, ignored rather than refused (decision
    /// 0104 §10). Each names the key and the keys its table does know.
    pub warnings: Vec<String>,
}

/// `[lang.<name>]`: one language an extension ships in (decision 0098 §1).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Lang {
    /// How it runs.
    pub runtime: RuntimeKind,
    /// `command`, `args`, `channel`…, as `[process]` takes them, when the
    /// table names a `command`.
    pub process: Option<ProcessSpec>,
    /// Its folder in the repository, for a build from source.
    pub path: Option<String>,
    /// Its entry file.
    pub entry: Option<String>,
    /// Its build command.
    pub build: Option<String>,
}

impl Lang {
    /// Default-order rank: compiled, then node, then python, then the rest
    /// (decision 0098 §1).
    fn rank(&self, name: &str) -> u8 {
        match (&self.runtime, name) {
            (RuntimeKind::Process | RuntimeKind::Native, _) => 0,
            (RuntimeKind::Node, _) | (_, "node") => 1,
            (RuntimeKind::Python, _) | (_, "python") => 2,
            _ => 3,
        }
    }
}

impl ExtensionManifest {
    /// Why credential `name` may not sign a request to `url`, or `None` when
    /// it may.
    ///
    /// A name bound with `domains` signs for those hosts only; a name written
    /// as a plain string signs for what `[requires] net` asks for. A name the
    /// manifest does not ask for signs for nothing.
    #[must_use]
    pub fn cred_refusal(&self, name: &str, url: &str) -> Option<String> {
        let (host, bare) = url_host(url);
        let allowed = if !self.declares_cred(name) {
            false
        } else if let Some(domains) = self.cred_domains.get(name) {
            domains
                .iter()
                .any(|d| scope_matches(d, &bare) || scope_matches(d, &host))
        } else {
            self.declares_net(url)
        };
        (!allowed).then(|| {
            format!(
                "`{ext}` may not send credential `{name}` to `{bare}`: its manifest binds                  `{name}` to no such domain (declare it in `[requires] creds` as                  `{{ name = \"{name}\", domains = [\"{bare}\"] }}`)",
                ext = self.name
            )
        })
    }

    /// The `[lang.*]` names in the default order: compiled, then node, then
    /// python, then the rest by name. Empty for a single top-level `runtime`.
    #[must_use]
    pub fn languages(&self) -> Vec<&str> {
        let mut out: Vec<&str> = self.langs.keys().map(String::as_str).collect();
        out.sort_by_key(|name| self.langs[*name].rank(name));
        out
    }

    /// The `[lang.*]` table `--lang <name>` picks, or the first in the default
    /// order when `name` is `None`. `Ok(None)`: no `[lang.*]` table, the
    /// manifest runs as its top-level `runtime`.
    ///
    /// # Errors
    ///
    /// [`ManifestError::Invalid`] when `name` has no table, naming the ones there are.
    pub fn lang(&self, name: Option<&str>) -> Result<Option<(&str, &Lang)>, ManifestError> {
        let Some(name) = name else {
            return Ok(self.languages().first().map(|n| (*n, &self.langs[*n])));
        };
        if let Some((key, lang)) = self.langs.get_key_value(name) {
            return Ok(Some((key.as_str(), lang)));
        }
        let have = if self.langs.is_empty() {
            format!(
                "it has no [lang.*] table and runs as `runtime = \"{}\"`",
                self.runtime
            )
        } else {
            format!("it has {}", self.languages().join(", "))
        };
        Err(ManifestError::Invalid {
            file: self.name.to_string(),
            message: format!("`{}` is not written in `{name}`: {have}", self.name),
        })
    }

    /// What loading this manifest should tell its author, without refusing
    /// it: keys this build does not know, and fields that still parse but no
    /// longer do anything.
    #[must_use]
    pub fn notes(&self) -> Vec<String> {
        let mut out = self.warnings.clone();
        if !self.provides.renderers.is_empty() {
            out.push(
                "renderers is unused: an extension never draws (decision 0085); \
                 declare [[provides.elements]] with a fallback instead"
                    .to_owned(),
            );
        }
        out
    }

    /// Whether `[requires] creds` asks for credential `name`.
    #[must_use]
    pub fn declares_cred(&self, name: &str) -> bool {
        match self.requires.get(&Aspect::Creds) {
            Some(Requirement::Unqualified(true)) => true,
            Some(Requirement::Scoped(names)) => names.iter().any(|n| scope_matches(n, name)),
            _ => false,
        }
    }

    /// Whether `[requires] net` asks for `url`.
    #[must_use]
    pub fn declares_net(&self, url: &str) -> bool {
        let (host, bare) = url_host(url);
        match self.requires.get(&Aspect::Net) {
            Some(Requirement::Unqualified(true)) => true,
            Some(Requirement::Scoped(net)) => net.iter().any(|p| {
                scope_matches(p, url) || scope_matches(p, &bare) || scope_matches(p, &host)
            }),
            _ => false,
        }
    }

    /// The schemes `[requires] web` lists (`http`, `https`, `file`); empty when it asks for none.
    #[must_use]
    pub fn web_schemes(&self) -> &[String] {
        match self.requires.get(&Aspect::Web) {
            Some(Requirement::Scoped(schemes)) => schemes,
            _ => &[],
        }
    }

    /// Parse a manifest that is already in memory.
    ///
    /// `file` is used only for error messages, and is required for exactly that
    /// reason: there is no way to produce an unattributable manifest error.
    ///
    /// # Errors
    ///
    /// [`ManifestError`], always at [`LoadStage::Manifest`].
    pub fn from_toml_str(src: &str, file: impl Into<String>) -> Result<Self, ManifestError> {
        let file = file.into();
        let syntax = |e: toml::de::Error| ManifestError::Syntax {
            file: file.clone(),
            message: e.message().to_owned(),
        };
        let mut table: toml::Table = toml::from_str(src).map_err(syntax)?;
        // A newer api is refused before its shape is read: its fields may not
        // parse here, and "update Orrery" is the fix, not a field.
        let api = table
            .get("extension")
            .and_then(|e| e.get("api"))
            .or_else(|| table.get("api"))
            .and_then(toml::Value::as_str)
            .and_then(|s| s.parse::<ApiVersion>().ok());
        if let Some(api) = api.filter(|a| !a.is_supported()) {
            return Err(unknown_api(file, api.major));
        }
        // What orrery/1 took is refused before unknown keys are dropped: a
        // dropped `[[provides.components]]` would load an extension that shows
        // nothing, with no word why.
        if let Some(message) = removed_ui_key(&table) {
            return Err(ManifestError::Invalid { file, message });
        }
        // Unknown keys warn and are dropped, one per pass (decision 0104 §10);
        // a wrong value still fails.
        let mut warnings = drop_unknown_accounts(&mut table);
        for warning in &warnings {
            tracing::warn!(file = %file, "{warning}");
        }
        let raw: RawManifest = loop {
            match toml::Value::Table(table.clone()).try_into() {
                Ok(raw) => break raw,
                Err(e) => match drop_unknown_key(&mut table, e.message()) {
                    Some(warning) => {
                        tracing::warn!(file = %file, "{warning}");
                        warnings.push(warning);
                    }
                    None => return Err(syntax(e)),
                },
            }
        };
        let mut manifest = raw.resolve(file)?;
        manifest.warnings = warnings;
        Ok(manifest)
    }

    /// Read and parse a manifest from disk.
    ///
    /// # Errors
    ///
    /// [`ManifestError`], always at [`LoadStage::Manifest`].
    pub fn from_path(path: impl AsRef<Path>) -> Result<Self, ManifestError> {
        let path = path.as_ref();
        let file = path.display().to_string();
        let src = std::fs::read_to_string(path).map_err(|e| ManifestError::Unreadable {
            file: file.clone(),
            message: e.to_string(),
        })?;
        Self::from_toml_str(&src, file)
    }

    /// Every `[requires] read`/`write` entry that is not a path a grant may name, in order: `~`,
    /// `..`, an absolute path, an empty entry ([`path_problem`]). Not a load refusal (an installed
    /// extension keeps loading, and the policy refuses such a path at run time anyway): `orrery ext
    /// pack`, `ext test`, `ext check` and every install refuse a manifest with one.
    #[must_use]
    pub fn grant_problems(&self) -> Vec<GrantProblem> {
        [Aspect::Read, Aspect::Write]
            .into_iter()
            .filter_map(|aspect| match self.requires.get(&aspect) {
                Some(Requirement::Scoped(entries)) => Some((aspect, entries)),
                _ => None,
            })
            .flat_map(|(aspect, entries)| {
                entries.iter().filter_map(move |entry| {
                    path_problem(entry).map(|problem| GrantProblem {
                        aspect,
                        entry: entry.clone(),
                        problem,
                    })
                })
            })
            .collect()
    }

    /// `[pack] exclude`, compiled once: what a walk of the folder leaves out.
    #[must_use]
    pub fn pack_filter(&self) -> PackFilter {
        let mut by_name = globset::GlobSetBuilder::new();
        let mut by_path = globset::GlobSetBuilder::new();
        let mut patterns = (Vec::new(), Vec::new());
        // Every pattern was checked by the parse, so a failing one is skipped, never fatal.
        for p in &self.pack_exclude {
            let Ok(glob) = pack_glob(p) else { continue };
            if glob.glob().contains('/') {
                by_path.add(glob);
                patterns.1.push(p.clone());
            } else {
                by_name.add(glob);
                patterns.0.push(p.clone());
            }
        }
        let empty = || globset::GlobSet::empty();
        PackFilter {
            by_name: by_name.build().unwrap_or_else(|_| empty()),
            by_path: by_path.build().unwrap_or_else(|_| empty()),
            patterns,
        }
    }

    /// The files in the package this manifest names, each with the key that names it: views, panes,
    /// JSON surfaces, and every language's `entry` and `./` program. `/`-separated, without `./`.
    #[must_use]
    pub fn package_files(&self) -> Vec<(String, String)> {
        let clean = |p: &str| p.replace('\\', "/").trim_start_matches("./").to_owned();
        let mut out: Vec<(String, String)> = Vec::new();
        for (id, v) in &self.views {
            out.push((clean(&v.entry), format!("[surface.{id}] entry")));
        }
        for (id, s) in &self.surfaces {
            out.push((clean(&s.path), format!("[surface.{id}] path")));
        }
        for p in &self.panes {
            out.push((clean(&p.entry), format!("[pane.{}] entry", p.id)));
        }
        let program = |at: String, p: &ProcessSpec| {
            p.command
                .starts_with("./")
                .then(|| (clean(&p.command), format!("{at} command")))
        };
        out.extend(
            self.process
                .as_ref()
                .and_then(|p| program("[process]".to_owned(), p)),
        );
        for (name, l) in &self.langs {
            out.extend(
                l.entry
                    .as_deref()
                    .map(|e| (clean(e), format!("[lang.{name}] entry"))),
            );
            out.extend(
                l.process
                    .as_ref()
                    .and_then(|p| program(format!("[lang.{name}]"), p)),
            );
        }
        out.sort();
        out.dedup_by(|a, b| a.0 == b.0);
        out
    }

    /// What this manifest asks for, as capabilities, in a stable order.
    ///
    /// This is the *ask*, not the grant. What it actually gets is whatever
    /// policy hands the loader, and the difference between the two is what
    /// turns a load into [`LoadOutcome::Degraded`](orrery_proto::LoadOutcome).
    #[must_use]
    pub fn capabilities(&self) -> Vec<Capability> {
        self.requires
            .iter()
            .filter_map(|(aspect, req)| req.capability(*aspect))
            .collect()
    }

    /// Everything this manifest promises, as ledger entries.
    #[must_use]
    pub fn contributions(&self) -> Vec<Contribution> {
        self.provides.contributions()
    }

    /// Which groups of the extension list it is in (decision 0144). A JSON
    /// surface shows inside Orrery's agent only, so it counts as agent until
    /// the app draws JSON surfaces.
    #[must_use]
    pub fn kinds(&self) -> Kinds {
        let p = &self.provides;
        let agent = [
            &p.tools,
            &p.providers,
            &p.agents,
            &p.workflows,
            &p.interceptors,
            &p.lifecycle,
            &p.graders,
            &p.skills,
            &p.mcp,
            &p.commands,
        ]
        .iter()
        .any(|c| !c.is_empty())
            // How Orrery's agent is shown and driven: its clients, elements, keys, placements.
            || !p.clients.is_empty()
            || !p.elements.is_empty()
            || !p.keys.is_empty()
            || !p.placements.is_empty()
            || p.memory.is_some()
            || p.session.is_some()
            || p.permissions.is_some()
            || p.router.is_some()
            || !self.surfaces.is_empty();
        Kinds {
            // A JSON surface draws in the desktop app too since decision 0155, so it is in both groups.
            workspace: !self.views.is_empty()
                || !p.launchers.is_empty()
                || !self.surfaces.is_empty(),
            agent,
        }
    }

    /// `[[provides.launchers]]`: the agent CLIs it brings (decision 0148).
    #[must_use]
    pub fn launchers(&self) -> &[LauncherDecl] {
        &self.provides.launchers
    }

    /// A hidden package that offers nothing (the relay, decision 0104 §4): a
    /// program delivered as an extension zip, never started as one.
    #[must_use]
    pub fn is_program_only(&self) -> bool {
        self.hidden && self.provides.contributions().is_empty() && !self.is_client_only()
    }

    /// Whether the package provides clients or elements and nothing a guest
    /// process would answer for: no tool, command or view to load, so there
    /// is no extension guest to start (a client is started when selected,
    /// decision 0037 §4).
    #[must_use]
    pub fn is_client_only(&self) -> bool {
        self.provides.contributions().is_empty()
            && (!self.provides.clients.is_empty() || !self.provides.elements.is_empty())
    }

    /// What this manifest asked for that a grant does not cover, in the words
    /// the ledger shows.
    ///
    /// The gap between the ask and the grant is exactly what turns a load into
    /// [`LoadOutcome::Degraded`](orrery_proto::LoadOutcome), so it is computed
    /// in one place and both the host and `ext test` call it. Two
    /// implementations of "is this granted" would agree right up until the day
    /// they did not.
    #[must_use]
    pub fn unmet(&self, granted: &[Capability]) -> Vec<String> {
        let mut problems = Vec::new();
        for want in self.capabilities() {
            if !granted.iter().any(|g| g.aspect == want.aspect) {
                problems.push(format!(
                    "no `{aspect}` grant: anything needing it is disabled",
                    aspect = aspect_name(want.aspect)
                ));
                continue;
            }
            for entry in &want.scope {
                if !covers(granted, want.aspect, Some(entry)) {
                    problems.push(format!(
                        "`{aspect}` is granted, but not over `{entry}`",
                        aspect = aspect_name(want.aspect)
                    ));
                }
            }
        }
        problems
    }
}

/// Whether a set of granted capabilities covers one aspect, optionally over one
/// name.
///
/// `scope: None` asks only whether the aspect is granted at all, which is the
/// question a tool's `requires` list asks at load time — before there is a path
/// or a program to check.
#[must_use]
pub fn covers(granted: &[Capability], aspect: Aspect, scope: Option<&str>) -> bool {
    granted
        .iter()
        .filter(|c| c.aspect == aspect)
        .any(|c| match scope {
            None => true,
            Some(what) => c.scope.is_empty() || c.scope.iter().any(|p| scope_matches(p, what)),
        })
}

/// Whether one scope pattern covers one name.
///
/// Glob-aware, because `read = ["$WORKSPACE/**"]` is the normal case and a
/// string comparison would refuse every real path. Windows separators are
/// normalised so a pattern written with `/` matches a path built with `\`.
///
/// This is *not* the narrowing the broker enforces — see `orrery-policy`. It is
/// the coarser question "would this ask fall inside this grant", which is what
/// a load-time report needs.
#[must_use]
pub fn scope_matches(pattern: &str, candidate: &str) -> bool {
    if pattern == candidate || pattern == "*" || pattern == "**" {
        return true;
    }
    let candidate = candidate.replace('\\', "/");
    globset::GlobBuilder::new(pattern)
        .literal_separator(false)
        .build()
        .map(|g| g.compile_matcher().is_match(&candidate))
        .unwrap_or(false)
}

/// Why a path an extension writes (a `[requires] read`/`write` entry, a `[pack] exclude` pattern)
/// could reach outside its folder or its workspace. Read by path components, never by matching text,
/// and fail closed: anything that is not plainly relative is one of these.
#[derive(Copy, Clone, Debug, PartialEq, Eq, Hash)]
pub enum PathProblem {
    /// Nothing written.
    Empty,
    /// Starts with `~`: no shell expands it, and home is not the extension's.
    Home,
    /// A `..` component: it climbs out of where it is read from.
    Parent,
    /// A root, a drive (`C:`), a UNC share (`\\server`) or any `:`: it names a place on one machine.
    Absolute,
}

impl PathProblem {
    /// What is wrong, in the words a refusal uses.
    #[must_use]
    pub const fn why(self) -> &'static str {
        match self {
            PathProblem::Empty => "it is empty",
            PathProblem::Home => "it starts with `~`, which nothing expands",
            PathProblem::Parent => "it names `..`",
            PathProblem::Absolute => "it is an absolute path",
        }
    }
}

/// The first problem of a path written relative to a root, or `None` when it stays inside.
///
/// `/` and `\` both separate (a manifest is read on every OS); `.` components are allowed. A first
/// component `$NAME` (`$WORKSPACE`, `$HOME`, `$STATE`) is a root the host fills, so it is relative.
#[must_use]
pub fn path_problem(path: &str) -> Option<PathProblem> {
    let path = path.trim();
    if path.is_empty() {
        return Some(PathProblem::Empty);
    }
    if path.starts_with(['/', '\\']) {
        return Some(PathProblem::Absolute);
    }
    let mut parts = path.split(['/', '\\']);
    let first = parts.next().unwrap_or_default();
    if first.starts_with('~') {
        return Some(PathProblem::Home);
    }
    let mut parts = std::iter::once(first).chain(parts);
    if parts.clone().any(|c| c.contains(':')) {
        return Some(PathProblem::Absolute);
    }
    parts.any(|c| c == "..").then_some(PathProblem::Parent)
}

/// One `[requires] read`/`write` entry that names no path a grant may hold ([`path_problem`]).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct GrantProblem {
    /// `read` or `write`.
    pub aspect: Aspect,
    /// The entry as written.
    pub entry: String,
    /// What is wrong with it.
    pub problem: PathProblem,
}

impl std::fmt::Display for GrantProblem {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(
            f,
            "grant `{}` in [requires] {}: {}; write a path inside the workspace such as `$WORKSPACE/notes/**`, or `workspace` for all of it",
            self.entry,
            aspect_name(self.aspect),
            self.problem.why()
        )
    }
}

/// A `[pack] exclude` pattern `orrery ext pack` cannot use, as the manifest is refused with.
fn pack_pattern_problem(pattern: &str) -> Option<String> {
    if let Some(p) = path_problem(pattern) {
        return Some(format!(
            "`[pack] exclude` has `{pattern}`: {}; write a pattern inside the folder, like `\"node_modules\"`, `\"*.log\"` or `\"docs/drafts\"`",
            p.why()
        ));
    }
    pack_glob(pattern).err().map(|e| {
        format!("`[pack] exclude` has `{pattern}`, which is not a pattern ({e}); write one like `\"*.log\"`")
    })
}

/// `pattern` as `[pack] exclude` matches it, without `./` before it or `/` after it.
fn pack_glob(pattern: &str) -> Result<globset::Glob, globset::Error> {
    let p = pattern.trim().replace('\\', "/");
    let p = p.trim_start_matches("./").trim_end_matches('/');
    globset::GlobBuilder::new(p).literal_separator(true).build()
}

/// `[pack] exclude`, compiled once for a walk ([`ExtensionManifest::pack_filter`]).
///
/// A pattern without `/` (`node_modules`, `*.log`) matches a file or folder of that name at any depth;
/// one with `/` (`docs/drafts`) matches the path from the folder's root. A folder that matches is left
/// out with everything under it, so a walk never enters it.
#[derive(Clone, Debug)]
pub struct PackFilter {
    by_name: globset::GlobSet,
    by_path: globset::GlobSet,
    patterns: (Vec<String>, Vec<String>),
}

impl PackFilter {
    /// The pattern that leaves out the entry at `rel` (`/`-separated, from the root), if any.
    /// Checks only `rel` itself: a walk asks for each folder before it enters it.
    #[must_use]
    pub fn excludes(&self, rel: &str) -> Option<&str> {
        fn hit<'a>(set: &globset::GlobSet, pats: &'a [String], what: &str) -> Option<&'a str> {
            set.matches(what).first().map(|&i| pats[i].as_str())
        }
        let name = rel.rsplit('/').next().unwrap_or(rel);
        hit(&self.by_name, &self.patterns.0, name)
            .or_else(|| hit(&self.by_path, &self.patterns.1, rel))
    }

    /// Whether nothing is left out.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.patterns.0.is_empty() && self.patterns.1.is_empty()
    }
}

/// The deserialise target. Translation #10: this is not the runtime type.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct RawManifest {
    /// The scaffolded spelling.
    api: Option<ApiVersion>,
    /// The scaffolded spelling.
    runtime: Option<RuntimeKind>,
    extension: RawExtension,
    #[serde(default)]
    provides: Provides,
    #[serde(default)]
    requires: BTreeMap<Aspect, RawRequirement>,
    #[serde(default)]
    process: Option<ProcessSpec>,
    #[serde(default)]
    grants: RawGrants,
    #[serde(default)]
    listing: ExtensionListing,
    #[serde(default)]
    lang: BTreeMap<String, RawLang>,
    #[serde(default)]
    surface: BTreeMap<String, RawSurface>,
    #[serde(default)]
    pane: BTreeMap<String, RawPane>,
    /// `[opens]`: pane id -> the endings it shows; checked by [`validate_opens`].
    #[serde(default)]
    opens: BTreeMap<String, Vec<String>>,
    /// `[app]`; checked by [`validate_app_folder`].
    #[serde(default)]
    app: RawApp,
    #[serde(default)]
    action: BTreeMap<String, RawAction>,
    /// `[[menu]]`: items added to named menus (decision 0190); checked by [`validate_menus`].
    #[serde(default)]
    menu: Vec<RawMenu>,
    /// `[settings]`: the keys it may keep in `[extensions.<id>]`, each with
    /// its values; read as written, then checked by [`validate_settings`].
    #[serde(default)]
    settings: BTreeMap<String, toml::Value>,
    /// `[pack]`: what `orrery ext pack` does with the folder.
    #[serde(default)]
    pack: RawPack,
}

/// `[app]` as written.
#[derive(Default, Deserialize)]
#[serde(deny_unknown_fields)]
struct RawApp {
    folder: Option<RawAppFolder>,
}

/// `[app.folder]` as written.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct RawAppFolder {
    #[serde(default)]
    pane: String,
    #[serde(default)]
    many: bool,
}

/// `[pack]` as written.
#[derive(Default, Deserialize)]
#[serde(deny_unknown_fields)]
struct RawPack {
    #[serde(default)]
    exclude: Vec<String>,
}

/// `[surface.<id>]` as written: a JSON surface (`path`) or a view (`entry`,
/// `place`, `title`); [`validate_surfaces`] tells them apart.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct RawSurface {
    path: Option<String>,
    entry: Option<String>,
    place: Option<String>,
    title: Option<String>,
    icon: Option<String>,
    rust: Option<String>,
    shows: Option<String>,
    height: Option<String>,
}

/// `[pane.<id>]` as written. Unknown keys are kept, not dropped, so [`validate_panes`] refuses them.
#[derive(Deserialize)]
struct RawPane {
    entry: Option<String>,
    title: Option<String>,
    icon: Option<String>,
    items: Option<bool>,
    once: Option<String>,
    #[serde(flatten)]
    extra: BTreeMap<String, toml::Value>,
}

/// `[action.<id>]` as written. Unknown keys are kept, not dropped, so [`validate_actions`] refuses them.
#[derive(Deserialize)]
struct RawAction {
    on: Option<String>,
    icon: Option<String>,
    title: Option<String>,
    when: Option<String>,
    run: Option<String>,
    #[serde(flatten)]
    extra: BTreeMap<String, toml::Value>,
}

/// `[[menu]]` as written. Unknown keys are kept, not dropped, so [`validate_menus`] refuses them.
#[derive(Deserialize)]
struct RawMenu {
    on: Option<toml::Value>,
    title: Option<String>,
    icon: Option<String>,
    action: Option<String>,
    when: Option<String>,
    #[serde(flatten)]
    extra: BTreeMap<String, toml::Value>,
}

/// `[lang.<name>]` as written: a runtime, and `[process]`'s keys or
/// `path`/`entry`/`build`.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct RawLang {
    runtime: RuntimeKind,
    command: Option<String>,
    #[serde(default)]
    args: Vec<String>,
    #[serde(default = "ApiVersion::current")]
    protocol: ApiVersion,
    #[serde(default)]
    env: BTreeMap<String, String>,
    #[serde(default)]
    channel: Channel,
    #[serde(default)]
    repeatable: Vec<String>,
    #[serde(default = "cache_offers_default")]
    cache_offers: bool,
    path: Option<String>,
    entry: Option<String>,
    build: Option<String>,
}

/// One `[requires]` entry as written: a [`Requirement`], or a `creds` list
/// whose entries may each bind a credential to the domains it may sign for.
#[derive(Deserialize)]
#[serde(untagged)]
enum RawRequirement {
    Plain(Requirement),
    Bound(Vec<RawScope>),
}

/// `"openai"`, or `{ name = "openai", domains = ["api.openai.com"] }`.
#[derive(Deserialize)]
#[serde(untagged)]
enum RawScope {
    Name(String),
    Bound { name: String, domains: Vec<String> },
}

/// Strings, so an unknown grant is reported with the ones that exist.
#[derive(Default, Deserialize)]
#[serde(deny_unknown_fields)]
struct RawGrants {
    #[serde(default)]
    client: Vec<String>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct RawExtension {
    api: Option<ApiVersion>,
    runtime: Option<RuntimeKind>,
    /// The canonical spelling.
    name: Option<String>,
    /// The scaffolded spelling.
    id: Option<String>,
    version: semver::Version,
    #[serde(default)]
    resident: bool,
    #[serde(default)]
    hidden: bool,
}

/// The refusal for an api major this build does not implement, with the fix.
fn unknown_api(file: String, found: u64) -> ManifestError {
    let hint = if found > SUPPORTED_API_MAJOR {
        format!(
            "it needs an Orrery newer than {}: update Orrery by running its installer again",
            env!("CARGO_PKG_VERSION")
        )
    } else {
        format!(
            "install a version of it written for orrery-ext/{OLDEST_API_MAJOR} to /{SUPPORTED_API_MAJOR}"
        )
    };
    ManifestError::UnknownApi {
        file,
        found,
        supported: SUPPORTED_API_MAJOR,
        hint,
    }
}

/// Drop each `[provides.accounts.<launcher>]` with a key it does not know, whole: `unsets` ignored alone would leave the
/// shell's key to pay under the name of the other account. What was dropped, and why.
fn drop_unknown_accounts(table: &mut toml::Table) -> Vec<String> {
    let mut said = Vec::new();
    if let Some(accounts) = table
        .get_mut("provides")
        .and_then(|p| p.get_mut("accounts"))
        .and_then(toml::Value::as_table_mut)
    {
        accounts.retain(|id, account| {
            match account.clone().try_into::<LauncherAccount>() {
                Err(e) if e.message().starts_with("unknown field `") => {
                    said.push(format!(
                        "`[provides.accounts.{id}]` ignored, so `{id}` has one account: {} (a key of a newer Orrery, or a typo: correct it, or update Orrery)",
                        e.message()
                    ));
                    false
                }
                _ => true,
            }
        });
    }
    said
}

/// Drop the key an "unknown field" error (in `[requires]`, "unknown variant")
/// names, and say so. `None` when the error is anything else or the key is
/// not found: the error then stands.
fn drop_unknown_key(table: &mut toml::Table, message: &str) -> Option<String> {
    let in_requires = message.starts_with("unknown variant `");
    if !in_requires && !message.starts_with("unknown field `") {
        return None;
    }
    let mut quoted = message.split('`').skip(1).step_by(2);
    let key = quoted.next()?.to_owned();
    let known: Vec<&str> = quoted.collect();
    let path = if in_requires {
        // A value's unknown variant (`channel = "tcp"`) is not here: only
        // `[requires]` is keyed by an enum.
        table.get_mut("requires")?.as_table_mut()?.remove(&key)?;
        format!("requires.{key}")
    } else {
        // The table that knows the most of the others: a smaller one inside it can hold the key too. Of two that know
        // as many, the one with no other key it does not know.
        let most = most_known(table, &key, &known);
        remove_in(table, &key, "", &|t| {
            known_in(t, &known) == most
                && t.keys().all(|k| *k == key || known.contains(&k.as_str()))
        })
        .or_else(|| {
            remove_in(table, &key, "", &|t| {
                most > 0 && known_in(t, &known) == most
            })
        })?
    };
    let known = if known.is_empty() {
        "no keys".to_owned()
    } else {
        known
            .iter()
            .map(|k| format!("`{k}`"))
            .collect::<Vec<_>>()
            .join(", ")
    };
    Some(format!(
        "unknown key `{path}` ignored (from a newer Orrery, or a typo): its table knows {known}"
    ))
}

/// How many keys of `table` are `known`.
fn known_in(table: &toml::Table, known: &[&str]) -> usize {
    table.keys().filter(|k| known.contains(&k.as_str())).count()
}

/// The most [`known_in`] a table that holds `key`, at any depth.
fn most_known(table: &toml::Table, key: &str, known: &[&str]) -> usize {
    let here = if table.contains_key(key) {
        known_in(table, known)
    } else {
        0
    };
    let inside = table.values().flat_map(|v| match v {
        toml::Value::Array(items) => items.iter().filter_map(toml::Value::as_table).collect(),
        v => v.as_table().into_iter().collect::<Vec<_>>(),
    });
    inside
        .map(|t| most_known(t, key, known))
        .fold(here, usize::max)
}

/// Remove `key` from the first table holding it that `fits`, depth first; its dotted path.
fn remove_in(
    table: &mut toml::Table,
    key: &str,
    at: &str,
    fits: &dyn Fn(&toml::Table) -> bool,
) -> Option<String> {
    if table.contains_key(key) && fits(table) {
        table.remove(key);
        return Some(format!("{at}{key}"));
    }
    for (name, value) in table.iter_mut() {
        let found = match value {
            toml::Value::Table(t) => remove_in(t, key, &format!("{at}{name}."), fits),
            toml::Value::Array(items) => items.iter_mut().enumerate().find_map(|(i, v)| {
                v.as_table_mut()
                    .and_then(|t| remove_in(t, key, &format!("{at}{name}[{i}]."), fits))
            }),
            _ => None,
        };
        if found.is_some() {
            return found;
        }
    }
    None
}

impl RawManifest {
    fn resolve(mut self, file: String) -> Result<ExtensionManifest, ManifestError> {
        let api = self
            .extension
            .api
            .or(self.api)
            .ok_or_else(|| ManifestError::MissingField {
                file: file.clone(),
                field: "api",
            })?;
        if !api.is_supported() {
            return Err(unknown_api(file, api.major));
        }

        let name = self.extension.name.or(self.extension.id).ok_or_else(|| {
            ManifestError::MissingField {
                file: file.clone(),
                field: "extension.name",
            }
        })?;
        let name = ExtId::new(name).map_err(|e| ManifestError::BadName {
            file: file.clone(),
            message: e.to_string(),
        })?;

        let mut langs = BTreeMap::new();
        for (key, raw) in self.lang {
            if key.is_empty() || key.contains('-') {
                return Err(ManifestError::Invalid {
                    file,
                    message: format!(
                        "`[lang.{key}]`: a language name is not empty and has no `-` \
                         (it ends the zip name); write `[lang.{}]`",
                        key.replace('-', "")
                    ),
                });
            }
            let process = raw.command.map(|command| ProcessSpec {
                command,
                args: raw.args,
                protocol: raw.protocol,
                env: raw.env,
                channel: raw.channel,
                repeatable: raw.repeatable,
                cache_offers: raw.cache_offers,
            });
            if raw.runtime == RuntimeKind::Process && process.is_none() {
                return Err(ManifestError::Invalid {
                    file,
                    message: format!(
                        "`[lang.{key}]` has `runtime = \"process\"` and no `command`: \
                         name the program to run, `command = \"./{name}\"`"
                    ),
                });
            }
            let lang = Lang {
                runtime: raw.runtime,
                process,
                path: raw.path,
                entry: raw.entry,
                build: raw.build,
            };
            langs.insert(key, lang);
        }
        // No top-level runtime: the default language's (decision 0098 §1).
        let default_lang = langs
            .iter()
            .min_by_key(|(k, l)| l.rank(k))
            .map(|(_, l)| l.clone());
        let (runtime, process) = match (self.extension.runtime.or(self.runtime), default_lang) {
            (None, Some(lang)) => (lang.runtime, self.process.or(lang.process)),
            (top, _) => (top.unwrap_or_default(), self.process),
        };
        if runtime == RuntimeKind::Process && process.is_none() {
            return Err(ManifestError::ProcessSpecMissing { file, runtime });
        }

        let grants = validate_clients(&file, &name, &self.provides, &self.grants)?;
        validate_keys(&file, &self.provides.keys)?;
        validate_placements(&file, &self.provides.placements)?;
        let (surfaces, views) = validate_surfaces(&file, api, self.surface)?;
        let mut panes = validate_panes(&file, api, self.pane, &surfaces, &views)?;
        validate_opens(&file, self.opens, &mut panes)?;
        let app_folder = validate_app_folder(&file, self.app.folder, &panes)?;
        let (actions, described) = validate_actions(&file, name.as_str(), self.action, &panes)?;
        let menus = validate_menus(&file, name.as_str(), self.menu, &described)?;
        for (id, account) in &self.provides.accounts {
            let Some(l) = self.provides.launchers.iter_mut().find(|l| l.id == *id) else {
                return Err(ManifestError::Invalid {
                    file,
                    message: format!(
                        "`[provides.accounts.{id}]` names no launcher of this extension: write the `id` of one of its `[[provides.launchers]]`"
                    ),
                });
            };
            l.account = Some(account.clone());
        }
        validate_launchers(&file, &self.provides.launchers)?;
        validate_declared(&file, &runtime, &self.provides, process.is_some())?;
        validate_listing(&file, &self.listing)?;
        let settings = validate_settings(&file, self.settings)?;
        if let Some(message) = self
            .pack
            .exclude
            .iter()
            .find_map(|p| pack_pattern_problem(p))
        {
            return Err(ManifestError::Invalid { file, message });
        }

        let mut requires = BTreeMap::new();
        let mut cred_domains = BTreeMap::new();
        for (aspect, raw) in self.requires {
            let requirement = match raw {
                RawRequirement::Plain(r) => r,
                RawRequirement::Bound(_) if aspect != Aspect::Creds => {
                    return Err(ManifestError::Invalid {
                        file,
                        message: format!(
                            "`[requires] {}` lists a table; only `creds` entries may be                              `{{ name = \"…\", domains = [\"…\"] }}`",
                            aspect_name(aspect)
                        ),
                    });
                }
                RawRequirement::Bound(scopes) => Requirement::Scoped(
                    scopes
                        .into_iter()
                        .map(|s| match s {
                            RawScope::Name(name) => name,
                            RawScope::Bound { name, domains } => {
                                cred_domains.insert(name.clone(), domains);
                                name
                            }
                        })
                        .collect(),
                ),
            };
            if aspect == Aspect::Web {
                validate_web(&file, &requirement)?;
            }
            requires.insert(aspect, requirement);
        }

        Ok(ExtensionManifest {
            api,
            name,
            version: self.extension.version,
            runtime,
            provides: self.provides,
            surfaces,
            views,
            panes,
            app_folder,
            actions,
            described,
            menus,
            requires,
            cred_domains,
            process,
            grants,
            listing: self.listing,
            resident: self.extension.resident,
            hidden: self.extension.hidden,
            langs,
            settings,
            pack_exclude: self.pack.exclude,
            warnings: Vec::new(),
        })
    }
}

/// The schemes `[requires] web` may list (decision 0184 §9): `http` and `https` pages, `file` this computer's files.
pub const WEB_SCHEMES: &[&str] = &["http", "https", "file"];

/// `[requires] web`: a list of [`WEB_SCHEMES`], never `true` (a person is asked for what it names).
fn validate_web(file: &str, requirement: &Requirement) -> Result<(), ManifestError> {
    let bad = |message: String| ManifestError::Invalid {
        file: file.to_owned(),
        message,
    };
    let fix = "list its schemes, like `web = [\"http\", \"https\", \"file\"]`";
    match requirement {
        Requirement::Unqualified(true) => Err(bad(format!(
            "`[requires] web = true` names no scheme: {fix}"
        ))),
        Requirement::Unqualified(false) => Ok(()),
        Requirement::Scoped(schemes) => {
            match schemes.iter().find(|s| !WEB_SCHEMES.contains(&s.as_str())) {
                Some(s) => Err(bad(format!(
                    "`[requires] web` lists `{s}`: use {}",
                    WEB_SCHEMES.join(", ")
                ))),
                None => Ok(()),
            }
        }
    }
}

/// `[listing]`: an `https://` homepage, and an image that is an `https://` URL
/// or a relative path that stays inside the package.
/// `[settings]`: each key a list of one or more non-empty strings, its values.
fn validate_settings(
    file: &str,
    raw: BTreeMap<String, toml::Value>,
) -> Result<BTreeMap<String, Vec<String>>, ManifestError> {
    let bad = |key: &str, why: &str| ManifestError::Invalid {
        file: file.to_owned(),
        message: format!(
            "`[settings] {key}` {why}: write the values it may take, like `{key} = [\"tree\", \"flat\"]`"
        ),
    };
    raw.into_iter()
        .map(|(key, value)| {
            let toml::Value::Array(items) = value else {
                return Err(bad(&key, "is not a list"));
            };
            if items.is_empty() {
                return Err(bad(&key, "lists no value"));
            }
            let values = items
                .into_iter()
                .map(|v| match v {
                    toml::Value::String(s) if !s.trim().is_empty() => Ok(s),
                    _ => Err(bad(&key, "has a value that is not a non-empty string")),
                })
                .collect::<Result<Vec<_>, _>>()?;
            Ok((key, values))
        })
        .collect()
}

fn validate_listing(file: &str, listing: &ExtensionListing) -> Result<(), ManifestError> {
    let bad = |message: String| ManifestError::Invalid {
        file: file.to_owned(),
        message,
    };
    if let Some(home) = &listing.homepage
        && !home.starts_with("https://")
    {
        return Err(bad(format!(
            "`[listing] homepage = \"{home}\"` is not an https:// URL: write the full https:// address"
        )));
    }
    if let Some(image) = &listing.image {
        let remote = image.starts_with("https://");
        // A colon is a scheme or a drive letter; neither stays inside the package.
        let inside = !image.is_empty()
            && !image.starts_with(['/', '\\'])
            && !image.contains(':')
            && !image.split(['/', '\\']).any(|part| part == "..");
        if !remote && !inside {
            return Err(bad(format!(
                "`[listing] image = \"{image}\"` must be an https:// URL or a path inside the package (no `..`, not absolute)"
            )));
        }
    }
    Ok(())
}

/// Whether `id` is a legal client or element id: non-empty, no whitespace or
/// upper case, so `--ui <id>` and `[ui] default` can be typed.
fn is_plain_id(id: &str) -> bool {
    !id.is_empty()
        && id
            .chars()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || matches!(c, '-' | '_' | '.'))
}

/// Everything about clients, elements and `[grants]` that TOML cannot say.
///
/// Every message names the entry and what to write instead: a person fixing
/// a manifest should not have to open the docs to learn the spelling.
/// `[[provides.keys]]`: no reserved key, no empty command.
fn validate_keys(file: &str, keys: &[KeyDecl]) -> Result<(), ManifestError> {
    for k in keys {
        let message = if let Some(reserved) = orrery_proto::ui::reserved_key(&k.key) {
            format!(
                "`[[provides.keys]]` binds `{}`, which is {reserved}: the host's own (Esc, ^C, ^D, Enter and Tab are reserved). Pick another key",
                k.key
            )
        } else if k.key.trim().is_empty() || k.command.trim().is_empty() {
            "`[[provides.keys]]` needs both `key` and `command`".to_owned()
        } else {
            continue;
        };
        return Err(ManifestError::Invalid {
            file: file.to_owned(),
            message,
        });
    }
    Ok(())
}

/// `[[provides.placements]]`: unique ids, a title, and a placement that is a
/// region of its own (inline is a turn's, hidden draws nothing).
fn validate_placements(file: &str, placements: &[PlacementDecl]) -> Result<(), ManifestError> {
    let bad = |message: String| ManifestError::Invalid {
        file: file.to_owned(),
        message,
    };
    let mut seen = std::collections::BTreeSet::new();
    for p in placements {
        if p.id.trim().is_empty() || p.title.trim().is_empty() {
            return Err(bad(
                "`[[provides.placements]]` needs `id`, `placement` and `title`".to_owned(),
            ));
        }
        if !seen.insert(p.id.as_str()) {
            return Err(bad(format!(
                "`[[provides.placements]]` declares `{}` twice: give each placement its own id",
                p.id
            )));
        }
        if matches!(
            p.placement,
            crate::Placement::Inline | crate::Placement::Hidden
        ) {
            return Err(bad(format!(
                "`[[provides.placements]]` `{}` uses `placement = \"{}\"`, which a manifest cannot declare: use band, pane.left, pane.right or footer",
                p.id, p.placement
            )));
        }
    }
    Ok(())
}

/// A manifest's JSON surfaces and its views, by id.
type SurfacesAndViews = (BTreeMap<String, SurfaceDecl>, BTreeMap<String, ViewDecl>);

/// Whether `path` is a file inside the package ending in one of `exts`.
fn inside_package(path: &str, exts: &[&str]) -> bool {
    let p = path.replace('\\', "/");
    let p = p.trim_start_matches("./");
    !p.is_empty()
        && !p.starts_with('/')
        && !p.contains(':')
        && !p.split('/').any(|seg| seg == "..")
        && exts.iter().any(|e| p.ends_with(e))
}

/// `[surface.<id>]`: an id like an extension's, and exactly one of `path` (a
/// JSON file inside the package, decision 0124) or `entry` (a `.jsx`/`.tsx`/
/// `.wasm` view inside it, decisions 0142, 0157). `place`, `title` and `rust`
/// belong to a view; `rust` only to a `.wasm` one.
fn validate_surfaces(
    file: &str,
    api: ApiVersion,
    raw: BTreeMap<String, RawSurface>,
) -> Result<SurfacesAndViews, ManifestError> {
    let bad = |message: String| ManifestError::Invalid {
        file: file.to_owned(),
        message,
    };
    let mut surfaces = BTreeMap::new();
    let mut views = BTreeMap::new();
    for (id, s) in raw {
        if !is_kebab_id(&id) {
            return Err(bad(format!(
                "`[surface.{id}]`: a surface id is lowercase words joined by `-`, like `[surface.pr-board]`"
            )));
        }
        match (s.path, s.entry) {
            (Some(_), Some(_)) => {
                return Err(bad(format!(
                    "`[surface.{id}]` has both `path` and `entry`: keep `path` for a JSON surface, or `entry` for a view (a .jsx or .tsx module), not both"
                )));
            }
            (None, None) => {
                return Err(bad(format!(
                    "`[surface.{id}]` needs `path = \"./{id}.json\"` (a JSON surface) or `entry = \"views/{id}.tsx\"` (a view)"
                )));
            }
            (Some(path), None) => {
                if !inside_package(&path, &[".json"]) {
                    return Err(bad(format!(
                        "`[surface.{id}] path = \"{path}\"`: the path is a JSON file inside the package, like `path = \"./{id}.json\"`"
                    )));
                }
                if let Some(key) = [
                    ("place", &s.place),
                    ("title", &s.title),
                    ("icon", &s.icon),
                    ("rust", &s.rust),
                    ("shows", &s.shows),
                    ("height", &s.height),
                ]
                .iter()
                .find_map(|(k, v)| v.is_some().then_some(*k))
                {
                    return Err(bad(format!(
                        "`[surface.{id}]` sets `{key}` beside `path`: a JSON surface says its {key} in its JSON file; `{key}` in orrery.toml is for a view (`entry`)"
                    )));
                }
                surfaces.insert(id, SurfaceDecl { path });
            }
            (None, Some(entry)) => {
                if api.major < 2 {
                    return Err(bad(format!(
                        "`[surface.{id}]` is a view (`entry`), which needs `api = \"orrery-ext/2\"`: write it in [extension]"
                    )));
                }
                if !inside_package(&entry, &[".jsx", ".tsx", ".wasm"]) {
                    return Err(bad(format!(
                        "`[surface.{id}] entry = \"{entry}\"`: the entry is a .jsx, .tsx or .wasm file inside the package, like `entry = \"views/{id}.tsx\"`"
                    )));
                }
                if let Some(rust) = &s.rust {
                    if !entry.ends_with(".wasm") {
                        return Err(bad(format!(
                            "`[surface.{id}] rust = \"{rust}\"` builds a WebAssembly view, so its entry is the built file: `entry = \"views/{id}.wasm\"`, or remove `rust` for a JSX view"
                        )));
                    }
                    // `.` is the package itself (a crate at the root); anything else is a folder inside it.
                    if rust.trim_start_matches("./") != "." && !inside_package(rust, &[""]) {
                        return Err(bad(format!(
                            "`[surface.{id}] rust = \"{rust}\"`: the crate is a folder inside the package, like `rust = \"views/{id}\"` or `rust = \".\"`"
                        )));
                    }
                }
                let place = match s.place.as_deref() {
                    None => ViewPlace::default(),
                    Some(p) => p.parse().map_err(|()| {
                        bad(format!(
                            "`[surface.{id}] place = \"{p}\"` is not a place: use {}",
                            ViewPlace::ALL.join(", ")
                        ))
                    })?,
                };
                if s.title.as_deref().is_some_and(|t| t.trim().is_empty()) {
                    return Err(bad(format!(
                        "`[surface.{id}] title` is empty: write what the block's header says, or remove the key"
                    )));
                }
                if s.icon.as_deref().is_some_and(|t| t.trim().is_empty()) {
                    return Err(bad(format!(
                        "`[surface.{id}] icon` is empty: name the icon its tab shows, like `icon = \"check-circle\"`, or remove the key"
                    )));
                }
                let shows = match s.shows.as_deref() {
                    None | Some("always") => ViewShows::Always,
                    Some("repository") => ViewShows::Repository,
                    Some("agent") => ViewShows::Agent,
                    Some(w) => {
                        return Err(bad(format!(
                            "`[surface.{id}] shows = \"{w}\"` is not a choice: use {}, or remove the key for always",
                            ViewShows::ALL.join(", ")
                        )));
                    }
                };
                let height = s
                    .height
                    .as_deref()
                    .map(|h| {
                        h.parse::<ViewHeight>()
                            .map_err(|why| bad(format!("`[surface.{id}] height = \"{h}\"`: {why}")))
                    })
                    .transpose()?;
                views.insert(
                    id,
                    ViewDecl {
                        entry,
                        rust: s.rust.map(std::path::PathBuf::from),
                        place,
                        title: s.title,
                        icon: s.icon,
                        shows,
                        height,
                    },
                );
            }
        }
    }
    Ok((surfaces, views))
}

/// An id like a surface's or a pane's: non-empty lowercase words joined by `-`.
fn is_kebab_id(id: &str) -> bool {
    !id.is_empty()
        && id
            .chars()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-')
}

/// `[pane.<id>]`: a kebab id not used by a surface of this manifest, a JSX or TSX `entry` in the
/// package (`.wasm` is refused for now), a non-empty `title`, and the optional `icon`, `items`
/// and `once`. Needs `api = "orrery-ext/2"`, as a view does.
fn validate_panes(
    file: &str,
    api: ApiVersion,
    raw: BTreeMap<String, RawPane>,
    surfaces: &BTreeMap<String, SurfaceDecl>,
    views: &BTreeMap<String, ViewDecl>,
) -> Result<Vec<PaneDecl>, ManifestError> {
    let bad = |message: String| ManifestError::Invalid {
        file: file.to_owned(),
        message,
    };
    let mut panes = Vec::new();
    for (id, p) in raw {
        if !is_kebab_id(&id) {
            return Err(bad(format!(
                "`[pane.{id}]`: a pane id is lowercase words joined by `-`, like `[pane.files]`"
            )));
        }
        if api.major < 2 {
            return Err(bad(format!(
                "`[pane.{id}]` is a pane (a JSX view), which needs `api = \"orrery-ext/2\"`: write it in [extension]"
            )));
        }
        if surfaces.contains_key(&id) || views.contains_key(&id) {
            return Err(bad(format!(
                "`[pane.{id}]` has the same id as a `[surface.{id}]` of this manifest: rename one of them"
            )));
        }
        if let Some(key) = p.extra.keys().next() {
            return Err(bad(format!(
                "`[pane.{id}]` has the key `{key}`, which a pane does not take: it takes `entry`, `title`, `icon`, `items` and `once`"
            )));
        }
        let Some(entry) = p.entry else {
            return Err(bad(format!(
                "`[pane.{id}]` needs `entry = \"panes/{id}.tsx\"`: the JSX module that draws the pane"
            )));
        };
        if entry.ends_with(".wasm") {
            return Err(bad(format!(
                "`[pane.{id}] entry = \"{entry}\"`: a pane is a JSX view for now: use a .tsx entry"
            )));
        }
        if !inside_package(&entry, &[".jsx", ".tsx"]) {
            return Err(bad(format!(
                "`[pane.{id}] entry = \"{entry}\"`: the entry is a .jsx or .tsx file inside the package, like `entry = \"panes/{id}.tsx\"`"
            )));
        }
        let Some(title) = p.title.filter(|t| !t.trim().is_empty()) else {
            return Err(bad(format!(
                "`[pane.{id}]` needs a non-empty `title`: the label its tab shows, like `title = \"Files\"`"
            )));
        };
        let once = match p.once.as_deref() {
            None => None,
            Some("tab") => Some(PaneOnce::Tab),
            Some("folder") => Some(PaneOnce::Folder),
            Some(w) => {
                return Err(bad(format!(
                    "`[pane.{id}] once = \"{w}\"` is not a choice: use {}, or remove the key for no limit",
                    PaneOnce::ALL.join(", ")
                )));
            }
        };
        panes.push(PaneDecl {
            id,
            entry,
            title,
            icon: p.icon,
            items: p.items.unwrap_or(false),
            once,
            opens: Vec::new(),
        });
    }
    Ok(panes)
}

/// `[opens]`: each key a pane this manifest declares, each value 1 to 32 [`file_ending`]s.
fn validate_opens(
    file: &str,
    raw: BTreeMap<String, Vec<String>>,
    panes: &mut [PaneDecl],
) -> Result<(), ManifestError> {
    let bad = |message: String| ManifestError::Invalid {
        file: file.to_owned(),
        message,
    };
    for (id, endings) in raw {
        let declared: Vec<String> = panes.iter().map(|p| p.id.clone()).collect();
        let Some(pane) = panes.iter_mut().find(|p| p.id == id) else {
            let fix = if declared.is_empty() {
                format!("add `[pane.{id}]`, or remove the line")
            } else {
                format!("use one of {}", declared.join(", "))
            };
            return Err(bad(format!(
                "`[opens] {id}`: this manifest declares no `[pane.{id}]`: {fix}"
            )));
        };
        if !(1..=32).contains(&endings.len()) {
            return Err(bad(format!(
                "`[opens] {id}` lists {} endings: name 1 to 32",
                endings.len()
            )));
        }
        for e in &endings {
            file_ending(e).map_err(|why| bad(format!("`[opens] {id}` has \"{e}\": {why}")))?;
        }
        pane.opens = endings;
    }
    Ok(())
}

/// `[app.folder]`: `pane` names a pane this manifest declares.
fn validate_app_folder(
    file: &str,
    raw: Option<RawAppFolder>,
    panes: &[PaneDecl],
) -> Result<Option<AppFolder>, ManifestError> {
    let Some(RawAppFolder { pane, many }) = raw else {
        return Ok(None);
    };
    if panes.iter().any(|p| p.id == pane) {
        return Ok(Some(AppFolder { pane, many }));
    }
    let declared: Vec<&str> = panes.iter().map(|p| p.id.as_str()).collect();
    let fix = if declared.is_empty() {
        "declare the pane that fills the folder, like `[pane.page]`, and name it, `pane = \"page\"`"
            .to_owned()
    } else {
        format!("use one of {}", declared.join(", "))
    };
    let what = if pane.is_empty() {
        "`[app.folder]` names no `pane`".to_owned()
    } else {
        format!("`[app.folder] pane = \"{pane}\"` is no pane of this manifest")
    };
    Err(ManifestError::Invalid {
        file: file.to_owned(),
        message: format!("{what}: {fix}"),
    })
}

/// `[action.<id>]`, two kinds by their keys. A button (decision 0184 §7: any of `on`, `icon`,
/// `when`, `run`): a kebab id, `on` (`pane:terminal`, or `pane:<id>` of a pane this manifest
/// declares), `icon`, `title` and `run` (each non-empty), and an optional `when` of four. Else a
/// described action (decision 0186): `title`, `description`, `input`, `returns`, `exposed`, read by
/// [`crate::action::descriptor`] as the command `<ext>.<id>`.
fn validate_actions(
    file: &str,
    ext: &str,
    raw: BTreeMap<String, RawAction>,
    panes: &[PaneDecl],
) -> Result<(Vec<ActionDecl>, Vec<crate::action::ActionDescriptor>), ManifestError> {
    let bad = |message: String| ManifestError::Invalid {
        file: file.to_owned(),
        message,
    };
    let mut actions = Vec::new();
    let mut described = Vec::new();
    for (id, a) in raw {
        if !is_kebab_id(&id) {
            return Err(bad(format!(
                "`[action.{id}]`: an action id is lowercase words joined by `-`, like `[action.commit]`"
            )));
        }
        let button = a.on.is_some() || a.icon.is_some() || a.when.is_some() || a.run.is_some();
        if !button {
            let mut table: serde_json::Map<String, Value> = a
                .extra
                .into_iter()
                .map(|(k, v)| (k, serde_json::to_value(v).unwrap_or(Value::Null)))
                .collect();
            if let Some(title) = a.title {
                table.insert("title".into(), Value::String(title));
            }
            // A table of none of a button's keys and no description reads as an unfinished button too.
            if !table.contains_key("description")
                && !table.contains_key("input")
                && !table.contains_key("exposed")
            {
                return Err(bad(format!(
                    "`[action.{id}]` needs `description` (a described action, run as `{ext}.{id}`) or `on = \"pane:terminal\"` (a button in a pane's header)"
                )));
            }
            let at = format!("[action.{id}]");
            described.push(
                crate::action::descriptor(&format!("{ext}.{id}"), &at, &Value::Object(table))
                    .map_err(bad)?,
            );
            continue;
        }
        if let Some(key) = a.extra.keys().next() {
            let fix = if ["description", "input", "returns", "exposed"].contains(&key.as_str()) {
                "a button runs a command named by `run`: describe that command in an `[action.<id>]` of its own, without `on`, `icon`, `when` and `run`".to_owned()
            } else {
                "it takes `on`, `icon`, `title`, `when` and `run`".to_owned()
            };
            return Err(bad(format!(
                "`[action.{id}]` has the key `{key}`, which an action does not take: {fix}"
            )));
        }
        let Some(on) = a.on else {
            return Err(bad(format!(
                "`[action.{id}]` needs `on = \"pane:terminal\"` or `on = \"pane:<id>\"`: where its button sits"
            )));
        };
        let on_pane = on
            .strip_prefix("pane:")
            .is_some_and(|p| p == "terminal" || panes.iter().any(|d| d.id == p));
        if !on_pane {
            let declared: Vec<&str> = panes.iter().map(|d| d.id.as_str()).collect();
            let declared = if declared.is_empty() {
                "this manifest declares no pane".to_owned()
            } else {
                format!("its panes are {}", declared.join(", "))
            };
            return Err(bad(format!(
                "`[action.{id}] on = \"{on}\"` is not a place for a button: use `\"pane:terminal\"`, or `\"pane:<id>\"` with the id of a pane this manifest declares ({declared})"
            )));
        }
        let Some(icon) = a.icon.filter(|s| !s.trim().is_empty()) else {
            return Err(bad(format!(
                "`[action.{id}]` needs a non-empty `icon`: the icon its button shows, like `icon = \"commit\"`"
            )));
        };
        let Some(title) = a.title.filter(|s| !s.trim().is_empty()) else {
            return Err(bad(format!(
                "`[action.{id}]` needs a non-empty `title`: the label its button shows"
            )));
        };
        let when = match a.when.as_deref() {
            None | Some("always") => ActionWhen::Always,
            Some("session.running") => ActionWhen::SessionRunning,
            Some("session.agent") => ActionWhen::SessionAgent,
            Some("folder.repository") => ActionWhen::FolderRepository,
            Some(w) => {
                return Err(bad(format!(
                    "`[action.{id}] when = \"{w}\"` is not a condition: use {}, or remove the key for always",
                    ActionWhen::ALL.join(", ")
                )));
            }
        };
        let Some(run) = a.run.filter(|s| !s.trim().is_empty()) else {
            return Err(bad(format!(
                "`[action.{id}]` needs a non-empty `run`: the command the button runs, like `run = \"files.commit\"`"
            )));
        };
        actions.push(ActionDecl {
            id,
            on,
            icon,
            title,
            when,
            run,
        });
    }
    Ok((actions, described))
}

/// `[[menu]]`: `on` (one menu name or a list: [`APP_MENUS`], `app.*`, or `<extension>.<name>`; never
/// `*`), non-empty `title` and `icon`, `action` naming one of `described` by its id, an optional
/// fixed `when`. Limit: whether the action's input fits each menu's subject is not checked here
/// (the subjects are the shell's, plan 64 step 5).
fn validate_menus(
    file: &str,
    ext: &str,
    raw: Vec<RawMenu>,
    described: &[crate::action::ActionDescriptor],
) -> Result<Vec<MenuDecl>, ManifestError> {
    let bad = |message: String| ManifestError::Invalid {
        file: file.to_owned(),
        message,
    };
    let mut menus = Vec::new();
    for (i, m) in raw.into_iter().enumerate() {
        let at = format!("[[menu]] {}", i + 1);
        if let Some(key) = m.extra.keys().next() {
            return Err(bad(format!(
                "`{at}` has the key `{key}`, which a menu item does not take: it takes `on`, `title`, `icon`, `action` and `when`"
            )));
        }
        let names: Vec<String> = match &m.on {
            Some(toml::Value::String(s)) => vec![s.clone()],
            Some(toml::Value::Array(a)) if !a.is_empty() && a.iter().all(toml::Value::is_str) => a
                .iter()
                .filter_map(|v| v.as_str().map(str::to_owned))
                .collect(),
            _ => {
                return Err(bad(format!(
                    "`{at}` needs `on`: a menu's name or a list of them, like `on = \"app.session\"` or `on = [\"app.session\", \"app.folder\"]`"
                )));
            }
        };
        for name in &names {
            let published = name
                .split_once('.')
                .is_some_and(|(e, n)| e != "app" && is_kebab_id(e) && is_kebab_id(n));
            if name == "*" {
                return Err(bad(format!(
                    "`{at}` has `on = \"*\"`: menus have different subjects, so name them: `app.*` for every app menu, or one of {}",
                    APP_MENUS.join(", ")
                )));
            }
            if name != "app.*" && !APP_MENUS.contains(&name.as_str()) && !published {
                return Err(bad(format!(
                    "`{at}` has `on = \"{name}\"`, which is not a menu: use {}, `app.*`, or a menu a view publishes as `<extension>.<name>`",
                    APP_MENUS.join(", ")
                )));
            }
        }
        let Some(title) = m.title.filter(|t| !t.trim().is_empty()) else {
            return Err(bad(format!(
                "`{at}` needs a non-empty `title`: the item's text"
            )));
        };
        let Some(icon) = m.icon.filter(|t| !t.trim().is_empty()) else {
            return Err(bad(format!(
                "`{at}` needs a non-empty `icon`: the icon before its text, like `icon = \"comment\"`"
            )));
        };
        let ids: Vec<&str> = described
            .iter()
            .filter_map(|d| d.id.strip_prefix(&format!("{ext}.")))
            .collect();
        let action = match m.action.as_deref().map(str::trim) {
            Some(a) if ids.contains(&a) => format!("{ext}.{a}"),
            given => {
                let have = if ids.is_empty() {
                    "this manifest describes none: add an `[action.<id>]` with a `description`"
                        .to_owned()
                } else {
                    format!("use one of {}", ids.join(", "))
                };
                return Err(bad(match given {
                    Some(a) => format!(
                        "`{at}` has `action = \"{a}\"`, which is not an `[action.<id>]` of this manifest: {have}"
                    ),
                    None => format!(
                        "`{at}` needs `action`: the id of an `[action.<id>]` of this manifest; {have}"
                    ),
                }));
            }
        };
        if m.when.as_deref().is_some_and(|w| w.trim().is_empty()) {
            return Err(bad(format!(
                "`{at}` has an empty `when`: write the condition, or remove the key"
            )));
        }
        menus.push(MenuDecl {
            on: names,
            title,
            icon,
            action,
            when: m.when,
        });
    }
    Ok(menus)
}

/// `[[provides.launchers]]`: a plain unique id, a title and a command, and an
/// `https://` install page when one is given.
fn validate_launchers(file: &str, launchers: &[LauncherDecl]) -> Result<(), ManifestError> {
    let bad = |message: String| ManifestError::Invalid {
        file: file.to_owned(),
        message,
    };
    let mut seen = std::collections::BTreeSet::new();
    for l in launchers {
        if !is_plain_id(&l.id) {
            return Err(bad(format!(
                "launcher id `{}` is not usable: use lower-case letters, digits, `-`, `_` or `.`, like `id = \"my-cli\"`",
                l.id
            )));
        }
        if !seen.insert(l.id.as_str()) {
            return Err(bad(format!(
                "launcher `{}` is declared twice: give each `[[provides.launchers]]` its own id",
                l.id
            )));
        }
        if l.title.trim().is_empty() || l.command.trim().is_empty() {
            return Err(bad(format!(
                "launcher `{}` needs a `title` (what New agent shows) and a `command` (the program to run)",
                l.id
            )));
        }
        if l.detect.first().is_some_and(|p| p.trim().is_empty()) {
            return Err(bad(format!(
                "launcher `{}` has an empty program in `detect`: write it like `detect = [\"{}\", \"--version\"]`",
                l.id, l.command
            )));
        }
        if let Some(url) = l.install.as_deref().filter(|u| !u.starts_with("https://")) {
            return Err(bad(format!(
                "launcher `{}` has `install = \"{url}\"`, which is not an https:// page: write the full https:// address of its install guide",
                l.id
            )));
        }
        if !l.resume.is_empty() && !l.resume.iter().any(|a| a.contains("{session}")) {
            return Err(bad(format!(
                "launcher `{}` has `resume` without `{{session}}`: write where the session's id goes, like `resume = [\"--resume\", \"{{session}}\"]`",
                l.id
            )));
        }
        if let Some(g) = l.glyph.as_deref() {
            let mut chars = g.chars();
            let one = matches!((chars.next(), chars.next()), (Some(c), None) if !c.is_whitespace() && !c.is_control());
            if !one {
                return Err(bad(format!(
                    "launcher `{}` has `glyph = \"{g}\"`: write one character, the nearest to its logo, like `glyph = \"✻\"`",
                    l.id
                )));
            }
        }
        if let Some(c) = l.color.as_deref() {
            let hex = c
                .strip_prefix('#')
                .is_some_and(|h| h.len() == 6 && h.chars().all(|d| d.is_ascii_hexdigit()));
            if !hex {
                return Err(bad(format!(
                    "launcher `{}` has `color = \"{c}\"`: write it as `#rrggbb`, like `color = \"#d97757\"`",
                    l.id
                )));
            }
        }
        choices(
            &l.id,
            ("models", &l.models),
            ("model", &l.model),
            "model",
            "--model",
        )
        .map_err(bad)?;
        choices(
            &l.id,
            ("efforts", &l.efforts),
            ("effort", &l.effort),
            "effort",
            "--effort",
        )
        .map_err(bad)?;
        check_env(&l.id, "env", &l.env).map_err(bad)?;
        if let Some(ask) = &l.ask {
            check_ask(l, ask).map_err(bad)?;
        }
        if let Some(account) = &l.account {
            check_account(l, account).map_err(bad)?;
        }
        if let Some(answers) = &l.answers {
            let Some(keys) = &answers.permission else {
                return Err(bad(format!(
                    "launcher `{}` has `answers` with nothing in it: write `answers = {{ permission = {{ allow = \"1\", deny = \"\\u001b\" }} }}`, or remove it",
                    l.id
                )));
            };
            for (field, value) in [("allow", &keys.allow), ("deny", &keys.deny)] {
                if !(1..=16).contains(&value.len()) {
                    return Err(bad(format!(
                        "launcher `{}` has `answers.permission.{field}` of {} bytes: write the 1 to 16 keys its CLI takes, like `{field} = \"1\"`",
                        l.id,
                        value.len()
                    )));
                }
            }
        }
    }
    Ok(())
}

/// Variables a launcher sets (`env`, `ask.env`): its CLI's own, never `PATH` nor the node's.
fn check_env(id: &str, key: &str, env: &BTreeMap<String, String>) -> Result<(), String> {
    for (name, value) in env {
        let upper = name.to_ascii_uppercase();
        let named = !name.starts_with(|c: char| c.is_ascii_digit())
            && !name.is_empty()
            && name.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_');
        if !named || upper == "PATH" || upper.starts_with("ORRERY_") {
            return Err(format!(
                "launcher `{id}` has `{key}.{name}`: name a variable of its CLI, in letters, digits and `_`; `PATH` and `ORRERY_*` are the node's"
            ));
        }
        if value.contains('\0') {
            return Err(format!(
                "launcher `{id}` has a NUL in `{key}.{name}`: remove it"
            ));
        }
    }
    Ok(())
}

/// `[provides.accounts.<launcher>]` holds, or why not with the fix.
fn check_account(l: &LauncherDecl, account: &LauncherAccount) -> Result<(), String> {
    use orrery_proto::terminal::ACCOUNT_UNSET_MAX;
    let (id, folder) = (&l.id, &account.folder);
    let own = |at: String, name: &str| {
        if orrery_proto::terminal::account_variable(name) {
            return Ok(());
        }
        Err(format!(
            "launcher `{id}` has `{at}`: name a variable of its CLI alone, in letters, digits and `_`; never `PATH`, `HOME`, `USERPROFILE`, `NODE_OPTIONS`, `LD_*`, `DYLD_*` or `ORRERY_*`"
        ))
    };
    own(format!("account.folder = \"{folder}\""), folder)?;
    let under_home = account.usual.strip_prefix("~/").is_some_and(|rest| {
        !rest.is_empty()
            && !rest.contains(['\\', '\0'])
            && rest.split('/').all(|p| !matches!(p, "" | "." | ".."))
    });
    if !under_home {
        return Err(format!(
            "launcher `{id}` has `account.usual = \"{}\"`: write the folder it uses without `{folder}`, from the home folder, like `usual = \"~/.claude\"`",
            account.usual
        ));
    }
    if let Some(first) = account.ready.first()
        && (first.trim().is_empty() || *first == l.command)
    {
        return Err(format!(
            "launcher `{id}` has `account.ready` starting with \"{first}\": write the arguments alone, like `ready = [\"auth\", \"status\"]`; the program is always its `command`"
        ));
    }
    if account.ready.is_empty() != account.signed_out.trim().is_empty() {
        return Err(format!(
            "launcher `{id}` has one of `account.ready` and `account.signed-out`: write both, or neither; `signed-out` is what `ready` prints when it is signed out, like `signed-out = \"Not logged in\"`"
        ));
    }
    if account.unset.len() > ACCOUNT_UNSET_MAX {
        return Err(format!(
            "launcher `{id}` has {} names in `account.unset`: write at most {ACCOUNT_UNSET_MAX}, those that would win over the folder",
            account.unset.len()
        ));
    }
    let set = |name: &str| l.env.keys().any(|k| k.eq_ignore_ascii_case(name));
    if set(folder) {
        return Err(format!(
            "launcher `{id}` has `{folder}` in `env` and as `account.folder`, which says it for each account: remove it from `env`"
        ));
    }
    for name in &account.unset {
        own(format!("account.unset = [\"{name}\"]"), name)?;
        if name.eq_ignore_ascii_case(folder) {
            return Err(format!(
                "launcher `{id}` has `{name}` in `account.unset` and as `account.folder`: remove it from `unset`"
            ));
        }
        if set(name) {
            return Err(format!(
                "launcher `{id}` has `{name}` in `env` and in `account.unset`: remove it from one of them"
            ));
        }
    }
    let Some(key) = &account.key else {
        return match &account.key_example {
            Some(_) => Err(format!(
                "launcher `{id}` has `account.key-example` without `account.key`: add `key`, the variable its CLI reads a key from, or remove the example"
            )),
            None => Ok(()),
        };
    };
    own(format!("account.key = \"{key}\""), key)?;
    if key.eq_ignore_ascii_case(folder) {
        return Err(format!(
            "launcher `{id}` has `{key}` as `account.folder` and as `account.key`: write the variable its CLI reads a key from in `key`"
        ));
    }
    if account.unset.iter().any(|n| n.eq_ignore_ascii_case(key)) {
        return Err(format!(
            "launcher `{id}` has `{key}` in `account.unset` and as `account.key`: remove it from `unset`"
        ));
    }
    if set(key) {
        return Err(format!(
            "launcher `{id}` has `{key}` in `env` and as `account.key`, which says it for each account: remove it from `env`"
        ));
    }
    if let Some(example) = &account.key_example
        && orrery_proto::terminal::plain_line(example, KEY_EXAMPLE_MAX).as_ref() != Some(example)
    {
        return Err(format!(
            "launcher `{id}` has an `account.key-example` that is not one line of 1 to {KEY_EXAMPLE_MAX} characters: shorten it, like `key-example = \"$WORK_KEY\"`"
        ));
    }
    Ok(())
}

/// `[provides.launchers.ask]` holds, or why not with the fix.
fn check_ask(l: &LauncherDecl, ask: &LauncherAsk) -> Result<(), String> {
    let id = &l.id;
    if ask.args.is_empty() {
        return Err(format!(
            "launcher `{id}` has `ask` without `args`: write what makes its CLI answer one question with every tool off, like `args = [\"-p\", \"--no-tools\"]`"
        ));
    }
    if !ask.system.is_empty() && !ask.system.iter().any(|a| a.contains("{system}")) {
        return Err(format!(
            "launcher `{id}` has `ask.system` without `{{system}}`: write where the instruction goes, like `system = [\"--system-prompt\", \"{{system}}\"]`, or remove it"
        ));
    }
    let u = &ask.usage;
    let pointers = [
        ("text", &ask.text),
        ("error", &ask.error),
        ("usage.input", &u.input),
        ("usage.output", &u.output),
        ("usage.cached", &u.cached),
        ("usage.written", &u.written),
        ("usage.cost", &u.cost),
    ];
    for (key, pointer) in pointers {
        match (pointer.as_deref(), ask.format) {
            (Some(_), AskFormat::Text) => {
                return Err(format!(
                    "launcher `{id}` has `ask.{key}` with `format = \"text\"`, where the whole output is the answer: write `format = \"json\"`, or remove `{key}`"
                ));
            }
            (Some(p), AskFormat::Json) if !is_json_pointer(p) => {
                return Err(format!(
                    "launcher `{id}` has `ask.{key} = \"{p}\"`, which is no JSON pointer: write the path from the top, each part after a `/`, like `\"/usage/input_tokens\"`"
                ));
            }
            (None, AskFormat::Json) if matches!(key, "text" | "error") => {
                return Err(format!(
                    "launcher `{id}` has `ask.format = \"json\"` without `{key}`: say where {} is, like `{key} = \"{}\"`",
                    if key == "text" {
                        "the answer"
                    } else {
                        "the true or false that marks an error"
                    },
                    if key == "text" {
                        "/result"
                    } else {
                        "/is_error"
                    },
                ));
            }
            _ => {}
        }
    }
    if let Some(first) = ask.ready.first()
        && (first.trim().is_empty() || *first == l.command)
    {
        return Err(format!(
            "launcher `{id}` has `ask.ready` starting with \"{first}\": write the arguments alone, like `ready = [\"auth\", \"status\"]`; the program is always its `command`"
        ));
    }
    let to = ask.sends_to.as_str();
    if to.chars().count() < 2 || orrery_proto::terminal::plain_line(to, 40).as_deref() != Some(to) {
        return Err(format!(
            "launcher `{id}` needs `ask.sends-to`, the company the text goes to, in 2 to 40 characters on one line, like `sends-to = \"Anthropic\"`"
        ));
    }
    check_env(id, "ask.env", &ask.env)?;
    for (tier, t) in [
        ("simple", &ask.tiers.simple),
        ("intelligent", &ask.tiers.intelligent),
    ] {
        for (key, value, list_key, list) in [
            ("model", &t.model, "models", &l.models),
            ("effort", &t.effort, "efforts", &l.efforts),
        ] {
            if let Some(v) = value.as_ref().filter(|v| !list.contains(v)) {
                let fix = if list.is_empty() {
                    format!("list it in the launcher's `{list_key}`, or remove the key")
                } else {
                    format!("use one of its `{list_key}`: {}", list.join(", "))
                };
                return Err(format!(
                    "launcher `{id}` has `ask.tiers.{tier}.{key} = \"{v}\"`, which its `{list_key}` do not have: {fix}"
                ));
            }
        }
    }
    Ok(())
}

/// A JSON pointer (RFC 6901) into an object: not the whole document, and `~` only as `~0` or `~1`.
fn is_json_pointer(p: &str) -> bool {
    p.starts_with('/')
        && p.split('~')
            .skip(1)
            .all(|rest| rest.starts_with(['0', '1']))
}

/// A launcher's pick list (`models`, `efforts`) and the arguments it adds
/// (`model`, `effort`): both or neither, the arguments naming `{word}`, and
/// at most 40 distinct ids a command line takes as one argument.
fn choices(
    id: &str,
    (list_key, list): (&str, &[String]),
    (args_key, args): (&str, &[String]),
    word: &str,
    flag: &str,
) -> Result<(), String> {
    let example_args = format!("{args_key} = [\"{flag}\", \"{{{word}}}\"]");
    match (list.is_empty(), args.is_empty()) {
        (true, true) => return Ok(()),
        (false, true) => {
            return Err(format!(
                "launcher `{id}` has `{list_key}` without `{args_key}`: say where the id goes, like `{example_args}`"
            ));
        }
        (true, false) => {
            return Err(format!(
                "launcher `{id}` has `{args_key}` without `{list_key}`: list the ids its CLI takes, like `{list_key} = [\"a\", \"b\"]`, or remove `{args_key}`"
            ));
        }
        (false, false) => {}
    }
    let placeholder = format!("{{{word}}}");
    if !args.iter().any(|a| a.contains(&placeholder)) {
        return Err(format!(
            "launcher `{id}` has `{args_key}` without `{placeholder}`: write where the id goes, like `{example_args}`"
        ));
    }
    if list.len() > 40 {
        return Err(format!(
            "launcher `{id}` lists {} `{list_key}`: keep it to 40, the ones people pick most",
            list.len()
        ));
    }
    let mut seen = std::collections::BTreeSet::new();
    for v in list {
        if v.is_empty() || v.starts_with('-') || v.chars().any(char::is_whitespace) {
            return Err(format!(
                "launcher `{id}` has `{list_key}` entry \"{v}\": write the id its CLI takes, with no spaces and no leading `-`, like \"{}\"",
                if word == "model" { "opus" } else { "high" }
            ));
        }
        if !seen.insert(v.as_str()) {
            return Err(format!(
                "launcher `{id}` lists \"{v}\" twice in `{list_key}`: keep one"
            ));
        }
    }
    Ok(())
}

/// `runtime = "none"`: nothing that needs code to answer it.
fn validate_declared(
    file: &str,
    runtime: &RuntimeKind,
    provides: &Provides,
    process: bool,
) -> Result<(), ManifestError> {
    if *runtime != RuntimeKind::Declared {
        return Ok(());
    }
    let bad = |message: String| ManifestError::Invalid {
        file: file.to_owned(),
        message,
    };
    if process {
        return Err(bad(
            "`runtime = \"none\"` starts no process, so `[process]` does nothing: remove it, or pick a runtime".to_owned(),
        ));
    }
    let code: Vec<String> = provides
        .contributions()
        .into_iter()
        .filter(|c| c.kind != ContributionKind::Skill)
        .map(|c| c.name)
        .chain(provides.clients.iter().map(|c| c.id.clone()))
        .collect();
    if !code.is_empty() {
        return Err(bad(format!(
            "`runtime = \"none\"` has no process, but the manifest provides {}, which need code to answer: \
             set a runtime (node, python, process…), or keep only surfaces, placements, keys, elements and skills",
            code.join(", ")
        )));
    }
    Ok(())
}

fn validate_clients(
    file: &str,
    ext: &ExtId,
    provides: &Provides,
    raw: &RawGrants,
) -> Result<Grants, ManifestError> {
    let bad = |message: String| ManifestError::Invalid {
        file: file.to_owned(),
        message,
    };

    let mut grants = Grants::default();
    for name in &raw.client {
        let grant: ClientGrant = name.parse().map_err(|()| {
            bad(format!(
                "`[grants] client` has `{name}`, which is not a grant: use {}",
                ClientGrant::ALL.join(", ")
            ))
        })?;
        if !grants.client.contains(&grant) {
            grants.client.push(grant);
        }
    }

    if provides.clients.is_empty() {
        if !grants.client.is_empty() {
            return Err(bad(format!(
                "`[grants] client` is set but `{ext}` provides no client: \
                 add a `[[provides.clients]]` entry, or remove the grant"
            )));
        }
    } else if !grants.has(ClientGrant::Draw) {
        return Err(bad(format!(
            "`{ext}` provides a client but `[grants] client` does not include \"draw\": \
             add\n[grants]\nclient = [\"draw\"]"
        )));
    }

    let mut seen = std::collections::BTreeSet::new();
    for client in &provides.clients {
        if !is_plain_id(&client.id) {
            return Err(bad(format!(
                "client id `{}` is not usable: use lower-case letters, digits, `-`, `_` or `.` \
                 (it is what `--ui` and `[ui] default` name)",
                client.id
            )));
        }
        if !seen.insert(client.id.as_str()) {
            return Err(bad(format!(
                "client `{}` is declared twice: give each `[[provides.clients]]` its own id",
                client.id
            )));
        }
        if client.entry.trim().is_empty() {
            return Err(bad(format!(
                "client `{}` has an empty `entry`: name what to run, relative to the extension's directory",
                client.id
            )));
        }
        if client
            .fixtures
            .as_deref()
            .is_some_and(|f| f.trim().is_empty())
        {
            return Err(bad(format!(
                "client `{}` has an empty `fixtures`: name the directory of conformance fixtures, relative to the extension's directory, or remove the key",
                client.id
            )));
        }
        let mut drawn = std::collections::BTreeSet::new();
        for element in &client.draws {
            if element.trim().is_empty() || !drawn.insert(element.as_str()) {
                return Err(bad(format!(
                    "client `{}` lists element `{element}` in `draws` twice or empty: list each element id once",
                    client.id
                )));
            }
        }
    }

    let mut seen = std::collections::BTreeSet::new();
    for element in &provides.elements {
        if !is_plain_id(&element.id) {
            return Err(bad(format!(
                "element id `{}` is not usable: use lower-case letters, digits, `-`, `_` or `.`, \
                 namespaced like `{ext}.card`",
                element.id
            )));
        }
        if crate::elements::is_tier1(&element.id) {
            return Err(bad(format!(
                "element `{}` is chrome: only the host provides it (invariant 12, decision 0039 §4); namespace yours like `{ext}.{}`",
                element.id, element.id
            )));
        }
        if !seen.insert(element.id.as_str()) {
            return Err(bad(format!(
                "element `{}` is declared twice: give each `[[provides.elements]]` its own id",
                element.id
            )));
        }
        if element.fallback.trim().is_empty() {
            return Err(bad(format!(
                "element `{}` has an empty `fallback`: name a core element a client that cannot draw it is sent",
                element.id
            )));
        }
        if element.fixture.trim().is_empty() {
            return Err(bad(format!(
                "element `{}` has an empty `fixture`: point at its conformance fixture, relative to the extension's directory",
                element.id
            )));
        }
    }
    Ok(grants)
}

#[cfg(test)]
mod channel_tests {
    use super::*;

    const BASE: &str = r#"
[extension]
api     = "orrery-ext/1"
name    = "bg"
version = "0.1.0"
runtime = "process"

[process]
command = "./bg"
"#;

    /// Invariant 10: a `[process]` table that names no channel keeps stdio.
    #[test]
    fn no_channel_is_stdio() {
        let m = ExtensionManifest::from_toml_str(BASE, "bg/orrery.toml").unwrap();
        assert_eq!(m.process.unwrap().channel, Channel::Stdio);
    }

    #[test]
    fn channel_pipe_and_stdio_parse_and_others_are_refused() {
        let pipe = format!("{BASE}channel = \"pipe\"\n");
        let m = ExtensionManifest::from_toml_str(&pipe, "bg/orrery.toml").unwrap();
        assert_eq!(m.process.unwrap().channel, Channel::Pipe);
        let stdio = format!("{BASE}channel = \"stdio\"\n");
        let m = ExtensionManifest::from_toml_str(&stdio, "bg/orrery.toml").unwrap();
        assert_eq!(m.process.unwrap().channel, Channel::Stdio);
        let tcp = format!("{BASE}channel = \"tcp\"\n");
        ExtensionManifest::from_toml_str(&tcp, "bg/orrery.toml").expect_err("only pipe or stdio");
    }
}

#[cfg(test)]
mod cache_offers_tests {
    use super::*;

    const BASE: &str = r#"
[extension]
api     = "orrery-ext/1"
name    = "bg"
version = "0.1.0"
runtime = "process"

[process]
command = "./bg"
"#;

    #[test]
    fn cache_offers_is_on_unless_the_manifest_turns_it_off() {
        let m = ExtensionManifest::from_toml_str(BASE, "bg/orrery.toml").unwrap();
        assert!(m.process.unwrap().cache_offers);
        let off = format!("{BASE}cache_offers = false\n");
        let m = ExtensionManifest::from_toml_str(&off, "bg/orrery.toml").unwrap();
        assert!(!m.process.unwrap().cache_offers);
    }
}

#[cfg(test)]
mod pane_action_tests {
    use super::*;

    const BASE: &str = r#"
[extension]
api     = "orrery-ext/2"
name    = "files"
version = "0.1.0"
"#;

    const PANE: &str = "[pane.files]\nentry = \"panes/files.tsx\"\ntitle = \"Files\"\n";

    /// The refusal message for `BASE` plus `extra`; the test fails when it loads.
    fn refused(extra: &str) -> String {
        ExtensionManifest::from_toml_str(&format!("{BASE}{extra}"), "files/orrery.toml")
            .expect_err("the manifest must be refused")
            .to_string()
    }

    #[test]
    fn an_app_folder_names_a_pane() {
        let read = |app: &str| {
            ExtensionManifest::from_toml_str(&format!("{BASE}{PANE}{app}"), "files/orrery.toml")
                .unwrap()
        };
        assert_eq!(read("").app_folder, None);
        assert_eq!(
            read("[app.folder]\npane = \"files\"\n").app_folder,
            Some(AppFolder {
                pane: "files".into(),
                many: false,
            })
        );
        assert!(
            read("[app.folder]\npane = \"files\"\nmany = true\n")
                .app_folder
                .unwrap()
                .many
        );
    }

    #[test]
    fn an_app_folder_of_no_pane_is_refused_with_the_names() {
        let e = refused(&format!("{PANE}[app.folder]\npane = \"pages\"\n"));
        assert!(
            e.contains(
                "`[app.folder] pane = \"pages\"` is no pane of this manifest: use one of files"
            ),
            "{e}"
        );
        let e = refused(&format!("{PANE}[app.folder]\nmany = true\n"));
        assert!(e.contains("names no `pane`: use one of files"), "{e}");
        let e = refused("[app.folder]\npane = \"page\"\n");
        assert!(e.contains("`[pane.page]`"), "{e}");
    }

    #[test]
    fn an_unknown_key_in_app_warns() {
        let src = format!(
            "{BASE}{PANE}[app]\nentry = \"app.ts\"\n[app.folder]\npane = \"files\"\npinned = true\n"
        );
        let m = ExtensionManifest::from_toml_str(&src, "files/orrery.toml").unwrap();
        assert_eq!(m.app_folder.unwrap().pane, "files");
        assert_eq!(m.warnings.len(), 2, "{:?}", m.warnings);
        assert!(
            ["`app.entry`", "`app.folder.pinned`"]
                .iter()
                .all(|k| m.warnings.iter().any(|w| w.contains(k))),
            "{:?}",
            m.warnings
        );
    }

    /// What an app from before `[app]` does with it: a top table nobody knows is dropped, and the pane stays.
    #[test]
    fn one_unknown_top_table_leaves_the_rest_of_the_manifest() {
        let src = format!("{BASE}{PANE}[later.folder]\npane = \"files\"\n");
        let m = ExtensionManifest::from_toml_str(&src, "files/orrery.toml").unwrap();
        assert_eq!(m.panes.len(), 1);
        assert!(m.warnings[0].contains("`later`"), "{:?}", m.warnings);
    }

    #[test]
    fn a_pane_and_actions_parse_to_their_decls() {
        let src = format!(
            "{BASE}{PANE}icon  = \"file\"\nitems = true\nonce  = \"folder\"\n\
             [action.open-files]\non = \"pane:files\"\nicon = \"file\"\ntitle = \"Open files\"\nrun = \"files.open\"\n\
             [action.commit]\non = \"pane:terminal\"\nicon = \"git\"\ntitle = \"Commit\"\nwhen = \"session.running\"\nrun = \"files.commit\"\n"
        );
        let m = ExtensionManifest::from_toml_str(&src, "files/orrery.toml").unwrap();
        assert_eq!(
            m.panes,
            vec![PaneDecl {
                id: "files".into(),
                entry: "panes/files.tsx".into(),
                title: "Files".into(),
                icon: Some("file".into()),
                items: true,
                once: Some(PaneOnce::Folder),
                opens: Vec::new(),
            }]
        );
        assert_eq!(
            m.actions.iter().map(|a| a.id.as_str()).collect::<Vec<_>>(),
            ["commit", "open-files"]
        );
        assert_eq!(
            m.actions[0],
            ActionDecl {
                id: "commit".into(),
                on: "pane:terminal".into(),
                icon: "git".into(),
                title: "Commit".into(),
                when: ActionWhen::SessionRunning,
                run: "files.commit".into(),
            }
        );
        assert_eq!(m.actions[1].when, ActionWhen::Always);
    }

    #[test]
    fn a_manifest_without_panes_has_none() {
        let m = ExtensionManifest::from_toml_str(BASE, "files/orrery.toml").unwrap();
        assert!(m.panes.is_empty() && m.actions.is_empty());
    }

    #[test]
    fn each_refusal_names_its_fix() {
        let cases: Vec<(String, &str)> = vec![
            (
                "[pane.files]\nentry = \"panes/files.wasm\"\ntitle = \"Files\"\n".into(),
                "use a .tsx entry",
            ),
            (
                format!("{PANE}colour = \"red\"\n"),
                "it takes `entry`, `title`, `icon`, `items` and `once`",
            ),
            (
                format!("[surface.files]\nentry = \"views/files.tsx\"\n{PANE}"),
                "rename one of them",
            ),
            (
                "[pane.files]\ntitle = \"Files\"\n".into(),
                "needs `entry = \"panes/files.tsx\"`",
            ),
            (
                "[pane.files]\nentry = \"panes/files.tsx\"\ntitle = \" \"\n".into(),
                "needs a non-empty `title`",
            ),
            (
                format!("{PANE}once = \"window\"\n"),
                "use tab, folder",
            ),
            (
                "[pane.Files]\nentry = \"panes/files.tsx\"\ntitle = \"Files\"\n".into(),
                "a pane id is lowercase words joined by `-`",
            ),
            (
                "[action.commit]\non = \"pane:nope\"\nicon = \"git\"\ntitle = \"Commit\"\nrun = \"x\"\n".into(),
                "use `\"pane:terminal\"`",
            ),
            (
                format!("{PANE}[action.commit]\non = \"pane:nope\"\nicon = \"git\"\ntitle = \"Commit\"\nrun = \"x\"\n"),
                "its panes are files",
            ),
            (
                format!("{PANE}[action.commit]\non = \"pane:files\"\nicon = \"git\"\ntitle = \"Commit\"\nwhen = \"always-on\"\nrun = \"x\"\n"),
                "use always, session.running, session.agent, folder.repository",
            ),
            (
                format!("{PANE}[action.commit]\non = \"pane:files\"\nicon = \"git\"\ntitle = \"Commit\"\nrun = \"x\"\ncolour = \"red\"\n"),
                "it takes `on`, `icon`, `title`, `when` and `run`",
            ),
            (
                format!("{PANE}[action.commit]\non = \"pane:files\"\nicon = \"git\"\ntitle = \"Commit\"\nrun = \" \"\n"),
                "needs a non-empty `run`",
            ),
            (
                format!("{PANE}[action.commit]\nicon = \"git\"\ntitle = \"Commit\"\nrun = \"x\"\n"),
                "needs `on = \"pane:terminal\"`",
            ),
        ];
        for (extra, fix) in &cases {
            let msg = refused(extra);
            assert!(msg.contains(fix), "`{fix}` missing from: {msg}");
        }
    }

    const COMMENT: &str = "[action.comment]\ntitle = \"Comment on a line\"\ndescription = \"Adds a review comment on one line.\"\nexposed = true\n[action.comment.input]\npath = \"string\"\nline = { type = \"number\" }\nnote = { type = \"string\", optional = true }\n[action.comment.returns]\nid = \"string\"\n";

    #[test]
    fn a_described_action_parses_beside_buttons() {
        let src = format!(
            "{BASE}{PANE}{COMMENT}[action.commit]\non = \"pane:files\"\nicon = \"git\"\ntitle = \"Commit\"\nrun = \"files.commit\"\n"
        );
        let m = ExtensionManifest::from_toml_str(&src, "files/orrery.toml").unwrap();
        assert_eq!(m.actions.len(), 1, "the button stays a button");
        let d = &m.described[0];
        assert_eq!(d.id, "files.comment", "named <extension>.<id>");
        assert!(d.exposed);
        assert_eq!(
            crate::action::shape(&d.input),
            "line (number), note (string, optional), path (string)"
        );
        assert_eq!(d.returns.as_ref().map(|r| r.len()), Some(1));
        let quiet = ExtensionManifest::from_toml_str(
            &format!(
                "{BASE}[action.tidy]\ntitle = \"Tidy\"\ndescription = \"Tidies the folder.\"\n"
            ),
            "files/orrery.toml",
        )
        .unwrap();
        assert!(!quiet.described[0].exposed, "exposed is false unless said");
    }

    #[test]
    fn a_described_action_refuses_with_the_key_and_the_fix() {
        let cases = [
            ("[action.tidy]\ntitle = \"Tidy\"\n", "needs `description`"),
            (
                "[action.tidy]\ndescription = \"Tidies.\"\n",
                "needs a non-empty `title`",
            ),
            (
                "[action.tidy]\ntitle = \"T\"\ndescription = \"D.\"\nexposed = \"yes\"\n",
                "write `exposed = true`",
            ),
            (
                "[action.tidy]\ntitle = \"T\"\ndescription = \"D.\"\n[action.tidy.input]\nn = \"int\"\n",
                "use string, number, boolean, object, array",
            ),
            (
                "[action.tidy]\ntitle = \"T\"\ndescription = \"D.\"\ncolour = 1\n",
                "has the key `colour`",
            ),
            (
                "[action.tidy]\non = \"pane:terminal\"\nicon = \"x\"\ntitle = \"T\"\nrun = \"x\"\ndescription = \"D.\"\n",
                "describe that command in an `[action.<id>]` of its own",
            ),
        ];
        for (extra, fix) in cases {
            let msg = refused(extra);
            assert!(
                msg.contains(fix) && msg.contains("[action.tidy]"),
                "`{fix}` missing from: {msg}"
            );
        }
    }

    #[test]
    fn a_menu_item_names_its_menus_and_its_action() {
        let src = format!(
            "{BASE}{COMMENT}[[menu]]\non = \"app.session\"\ntitle = \"Comment\"\nicon = \"comment\"\naction = \"comment\"\n\
             [[menu]]\non = [\"app.*\", \"files.file\"]\ntitle = \"Comment here\"\nicon = \"comment\"\naction = \"comment\"\nwhen = \"rs\"\n"
        );
        let m = ExtensionManifest::from_toml_str(&src, "files/orrery.toml").unwrap();
        assert_eq!(m.menus.len(), 2);
        assert_eq!(m.menus[0].on, ["app.session"]);
        assert_eq!(m.menus[0].action, "files.comment");
        assert_eq!(m.menus[1].on, ["app.*", "files.file"]);
        assert_eq!(m.menus[1].when.as_deref(), Some("rs"));
        let item = |on: &str, action: &str| {
            format!(
                "{COMMENT}[[menu]]\non = {on}\ntitle = \"C\"\nicon = \"c\"\naction = \"{action}\"\n"
            )
        };
        let cases = [
            (item("\"*\"", "comment"), "`app.*` for every app menu"),
            (
                item("\"app.window\"", "comment"),
                "is not a menu: use app.session",
            ),
            (item("[]", "comment"), "needs `on`"),
            (item("\"app.session\"", "nope"), "use one of comment"),
            (
                "[[menu]]\non = \"app.tab\"\ntitle = \"C\"\nicon = \"c\"\naction = \"x\"\n"
                    .to_owned(),
                "describes none",
            ),
            (
                format!(
                    "{COMMENT}[[menu]]\non = \"app.tab\"\ntitle = \"C\"\naction = \"comment\"\n"
                ),
                "needs a non-empty `icon`",
            ),
            (
                format!(
                    "{COMMENT}[[menu]]\non = \"app.tab\"\ntitle = \"C\"\nicon = \"c\"\naction = \"comment\"\nkey = \"x\"\n"
                ),
                "a menu item does not take",
            ),
        ];
        for (extra, fix) in &cases {
            let msg = refused(extra);
            assert!(msg.contains(fix), "`{fix}` missing from: {msg}");
        }
    }

    #[test]
    fn a_sidebar_view_has_a_height() {
        let view = |extra: &str| {
            format!(
                "{BASE}[surface.backlog]\nentry = \"views/backlog.tsx\"\nplace = \"sidebar.top\"\n{extra}"
            )
        };
        let m = ExtensionManifest::from_toml_str(&view(""), "files/orrery.toml").unwrap();
        let v = &m.views["backlog"];
        assert_eq!(v.place, ViewPlace::SidebarTop);
        assert_eq!(
            v.height.unwrap_or_default(),
            ViewHeight::Percent(25),
            "a quarter by default"
        );
        let m =
            ExtensionManifest::from_toml_str(&view("height = \"240px\"\n"), "files/orrery.toml")
                .unwrap();
        assert_eq!(m.views["backlog"].height, Some(ViewHeight::Pixels(240)));
        let m = ExtensionManifest::from_toml_str(&view("height = \"30%\"\n"), "files/orrery.toml")
            .unwrap();
        assert_eq!(
            m.views["backlog"].height.map(|h| h.to_string()).as_deref(),
            Some("30%")
        );
        assert_eq!(
            "sidebar.bottom".parse::<ViewPlace>(),
            Ok(ViewPlace::SidebarBottom)
        );
        for wrong in ["0%", "120%", "30", "tall", "0px", "-4px"] {
            let msg = refused(&view(&format!("height = \"{wrong}\"\n")).replacen(BASE, "", 1));
            assert!(
                msg.contains("[surface.backlog] height") && msg.contains("\"240px\""),
                "{wrong}: {msg}"
            );
        }
    }

    #[test]
    fn a_pane_needs_api_two_like_a_view() {
        let src = "[extension]\napi = \"orrery-ext/1\"\nname = \"files\"\nversion = \"0.1.0\"\n";
        let src = format!("{src}{PANE}");
        let msg = ExtensionManifest::from_toml_str(&src, "files/orrery.toml")
            .expect_err("refused")
            .to_string();
        assert!(msg.contains("needs `api = \"orrery-ext/2\"`"), "{msg}");
    }

    #[test]
    fn requires_web_lists_its_schemes() {
        let m = ExtensionManifest::from_toml_str(
            &format!("{BASE}[requires]\nweb = [\"http\", \"https\", \"file\"]\n"),
            "files/orrery.toml",
        )
        .unwrap();
        assert_eq!(m.web_schemes(), ["http", "https", "file"]);
        let none = ExtensionManifest::from_toml_str(BASE, "files/orrery.toml").unwrap();
        assert!(none.web_schemes().is_empty());
    }

    #[test]
    fn requires_web_refuses_true_and_other_schemes_with_the_fix() {
        let msg = refused("[requires]\nweb = true\n");
        assert!(
            msg.contains("names no scheme")
                && msg.contains("web = [\"http\", \"https\", \"file\"]"),
            "{msg}"
        );
        let msg = refused("[requires]\nweb = [\"https\", \"ftp\"]\n");
        assert!(msg.contains("lists `ftp`: use http, https, file"), "{msg}");
    }
}

#[cfg(test)]
mod package_path_tests {
    use super::*;

    const BASE: &str =
        "[extension]\napi = \"orrery-ext/2\"\nname = \"notes\"\nversion = \"0.1.0\"\n";

    fn parse(extra: &str) -> Result<ExtensionManifest, String> {
        ExtensionManifest::from_toml_str(&format!("{BASE}{extra}"), "notes/orrery.toml")
            .map_err(|e| e.to_string())
    }

    #[test]
    fn a_path_is_read_by_its_components() {
        for ok in [
            "workspace",
            "processes",
            "**",
            "*",
            "$WORKSPACE/**",
            "$HOME/.orrery/agents/**",
            "$STATE/**",
            "notes/",
            "./a/b.txt",
            "a..b",
            "x~",
        ] {
            assert_eq!(path_problem(ok), None, "{ok}");
        }
        let cases = [
            ("", PathProblem::Empty),
            ("  ", PathProblem::Empty),
            ("~", PathProblem::Home),
            ("~/notes", PathProblem::Home),
            ("~user/x", PathProblem::Home),
            ("..", PathProblem::Parent),
            ("notes/../../etc", PathProblem::Parent),
            ("$WORKSPACE/../x", PathProblem::Parent),
            ("a\\..\\b", PathProblem::Parent),
            ("/etc/passwd", PathProblem::Absolute),
            ("\\\\server\\share", PathProblem::Absolute),
            ("C:\\Users", PathProblem::Absolute),
            ("c:x", PathProblem::Absolute),
            ("notes/C:/x", PathProblem::Absolute),
        ];
        for (path, want) in cases {
            assert_eq!(path_problem(path), Some(want), "{path:?}");
        }
    }

    #[test]
    fn grant_problems_name_each_bad_entry_with_the_fix() {
        let m = parse("[requires]\nread = [\"$WORKSPACE/**\", \"~/notes\"]\nwrite = [\"../out\", \"/tmp/x\", \"workspace\"]\nspawn = [\"/bin/git\"]\n").unwrap();
        let got: Vec<_> = m
            .grant_problems()
            .into_iter()
            .map(|g| (g.aspect, g.entry, g.problem))
            .collect();
        assert_eq!(
            got,
            [
                (Aspect::Read, "~/notes".to_owned(), PathProblem::Home),
                (Aspect::Write, "../out".to_owned(), PathProblem::Parent),
                (Aspect::Write, "/tmp/x".to_owned(), PathProblem::Absolute),
            ]
        );
        let text = m.grant_problems()[0].to_string();
        assert!(
            text.starts_with("grant `~/notes` in [requires] read:")
                && text.contains("$WORKSPACE/notes/**"),
            "{text}"
        );
        assert!(
            parse("[requires]\nread = true\n")
                .unwrap()
                .grant_problems()
                .is_empty()
        );
    }

    #[test]
    fn every_first_party_manifest_has_good_grants() {
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../extensions");
        let mut seen = 0;
        let mut stack = vec![root];
        while let Some(dir) = stack.pop() {
            let Ok(entries) = std::fs::read_dir(&dir) else {
                continue;
            };
            for e in entries.flatten() {
                let p = e.path();
                if p.is_dir() && e.file_name() != "node_modules" && e.file_name() != "target" {
                    stack.push(p);
                } else if e.file_name() == "orrery.toml"
                    && let Ok(m) = ExtensionManifest::from_path(&p)
                {
                    seen += 1;
                    assert_eq!(m.grant_problems(), [], "{}", p.display());
                }
            }
        }
        assert!(seen > 10, "found {seen} manifests");
    }

    #[test]
    fn pack_exclude_matches_by_name_or_by_path() {
        let m = parse(
            "[pack]\nexclude = [\"node_modules\", \"*.log\", \"docs/drafts/\", \"./dist\"]\n",
        )
        .unwrap();
        let f = m.pack_filter();
        assert_eq!(f.excludes("node_modules"), Some("node_modules"));
        assert_eq!(f.excludes("views/node_modules"), Some("node_modules"));
        assert_eq!(f.excludes("logs/run.log"), Some("*.log"));
        assert_eq!(f.excludes("docs/drafts"), Some("docs/drafts/"));
        assert_eq!(f.excludes("dist"), Some("./dist"));
        assert_eq!(
            f.excludes("a/docs/drafts"),
            None,
            "a path pattern is from the root"
        );
        assert_eq!(f.excludes("views/panel.tsx"), None);
        assert!(parse("").unwrap().pack_filter().is_empty());
    }

    #[test]
    fn a_pack_pattern_that_leaves_the_folder_is_refused_with_the_fix() {
        for bad in ["../x", "/abs", "C:\\x", "~/x", "", "a/../b"] {
            let msg = parse(&format!("[pack]\nexclude = [{bad:?}]\n")).expect_err(bad);
            assert!(
                msg.contains("`[pack] exclude` has") && msg.contains("inside the folder"),
                "{bad}: {msg}"
            );
        }
        let msg = parse("[pack]\nexclude = [\"a[\"]\n").expect_err("bad glob");
        assert!(msg.contains("is not a pattern"), "{msg}");
    }

    #[test]
    fn a_view_surface_takes_an_icon_and_a_json_one_does_not() {
        let m = parse("[surface.notes]\nentry = \"views/notes.tsx\"\nicon = \"check-circle\"\n")
            .unwrap();
        assert_eq!(m.views["notes"].icon.as_deref(), Some("check-circle"));
        let msg =
            parse("[surface.notes]\nentry = \"views/notes.tsx\"\nicon = \" \"\n").unwrap_err();
        assert!(msg.contains("icon` is empty"), "{msg}");
        let msg = parse("[surface.notes]\npath = \"./notes.json\"\nicon = \"x\"\n").unwrap_err();
        assert!(msg.contains("sets `icon` beside `path`"), "{msg}");
    }

    #[test]
    fn package_files_lists_what_the_manifest_names() {
        let m = parse("[surface.notes]\nentry = \"./views/notes.tsx\"\n[pane.board]\nentry = \"panes/board.tsx\"\ntitle = \"Board\"\n").unwrap();
        let files: Vec<_> = m.package_files().into_iter().map(|(f, _)| f).collect();
        assert_eq!(files, ["panes/board.tsx", "views/notes.tsx"]);
    }
}

/// A URL's host with its port, and without, read as the HTTP client reads
/// it. Empty when it does not parse, which no declared domain matches.
fn url_host(url: &str) -> (String, String) {
    let Some(bare) = crate::endpoint::host_of(url) else {
        return (String::new(), String::new());
    };
    let host = match url::Url::parse(url.trim()).ok().and_then(|u| u.port()) {
        Some(port) => format!("{bare}:{port}"),
        None => bare.clone(),
    };
    (host, bare)
}

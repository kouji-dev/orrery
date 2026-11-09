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

/// The major of the extension API this build implements.
///
/// A manifest naming any other major is refused at [`LoadStage::Manifest`]:
/// loading it half-way and discovering the mismatch at the first call would put
/// the failure somewhere a person cannot act on it.
pub const SUPPORTED_API_MAJOR: u64 = 1;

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
        self.major == SUPPORTED_API_MAJOR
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
    /// (decision 0092 §3). It may provide only what the host draws or runs
    /// itself: components, placements, actions, keys, elements and skills.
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
        components: ComponentDecl,
    }
    tables {
        actions: ActionDecl,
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
    /// A component this manifest declares, drawn here (decision 0092 §3).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub component: Option<String>,
    /// Where the component's data comes from; needs `component`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub data: Option<DataSource>,
}

/// Where a declared placement's data comes from (decision 0092 §3).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(untagged)]
pub enum DataSource {
    /// `data = { file = "ci.json" }`: a JSON file in the workspace, re-read
    /// when it changes. Needs `[requires] read` over it.
    File {
        /// The path, relative to the workspace.
        file: String,
    },
    /// `data = "$session"`: a value the host already holds, one of
    /// [`DataSource::HOST_VALUES`].
    Host(String),
}

impl DataSource {
    /// The host values a placement may name.
    pub const HOST_VALUES: &'static [&'static str] = &["$session", "$cost", "$git", "$tasks"];
}

/// `[[provides.components]]`: a structure over the catalog, by name
/// (decision 0092 §1). The structure stays JSON here; the catalog check is
/// the host's, when it loads.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ComponentDecl {
    /// Its name, unique in this manifest: `ui.show {component}` and
    /// `[[provides.placements]] component` use it.
    pub name: String,
    /// One line on what it shows, for people and the agent's tool search.
    pub summary: String,
    /// The structure, inline.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub structure: Option<serde_json::Value>,
    /// Or a JSON file in the package holding it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub file: Option<String>,
    /// A JSON Schema for its data; its `default`s fill missing data.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub schema: Option<serde_json::Value>,
}

/// `[provides.actions.<name>]`: what a pressed button in a declared
/// component does, with exactly one of `send` or `command`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ActionDecl {
    /// A message to the agent, shown as the extension's, never the person's.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub send: Option<String>,
    /// A slash command, `/cmd args`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub command: Option<String>,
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
        // Unknown keys warn and are dropped, one per pass (decision 0104 §10);
        // a wrong value still fails.
        let mut warnings = Vec::new();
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
        format!("install a version of it written for orrery-ext/{SUPPORTED_API_MAJOR}")
    };
    ManifestError::UnknownApi {
        file,
        found,
        supported: SUPPORTED_API_MAJOR,
        hint,
    }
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
        remove_in(table, &key, &known, "")?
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

/// Remove `key` from the first table holding it whose other keys are all
/// `known`, depth first; its dotted path.
fn remove_in(table: &mut toml::Table, key: &str, known: &[&str], at: &str) -> Option<String> {
    if table.contains_key(key)
        && table
            .keys()
            .all(|k| k == key || known.contains(&k.as_str()))
    {
        table.remove(key);
        return Some(format!("{at}{key}"));
    }
    for (name, value) in table.iter_mut() {
        let found = match value {
            toml::Value::Table(t) => remove_in(t, key, known, &format!("{at}{name}.")),
            toml::Value::Array(items) => items.iter_mut().enumerate().find_map(|(i, v)| {
                v.as_table_mut()
                    .and_then(|t| remove_in(t, key, known, &format!("{at}{name}[{i}].")))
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
    fn resolve(self, file: String) -> Result<ExtensionManifest, ManifestError> {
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
        validate_components(&file, &self.provides)?;
        validate_declared(&file, &runtime, &self.provides, process.is_some())?;
        validate_listing(&file, &self.listing)?;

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
            requires.insert(aspect, requirement);
        }

        validate_file_sources(
            &file,
            &self.provides.placements,
            requires.get(&Aspect::Read),
        )?;

        Ok(ExtensionManifest {
            api,
            name,
            version: self.extension.version,
            runtime,
            provides: self.provides,
            requires,
            cred_domains,
            process,
            grants,
            listing: self.listing,
            resident: self.extension.resident,
            hidden: self.extension.hidden,
            langs,
            warnings: Vec::new(),
        })
    }
}

/// `[listing]`: an `https://` homepage, and an image that is an `https://` URL
/// or a relative path that stays inside the package.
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

/// `[[provides.components]]` and `[provides.actions]`: unique names, one
/// structure source each, placements naming a declared component with a data
/// source it can use, actions with exactly one of `send` or `command`.
fn validate_components(file: &str, provides: &Provides) -> Result<(), ManifestError> {
    let bad = |message: String| ManifestError::Invalid {
        file: file.to_owned(),
        message,
    };
    let mut names = std::collections::BTreeSet::new();
    for c in &provides.components {
        if c.name.trim().is_empty() || c.summary.trim().is_empty() {
            return Err(bad(
                "`[[provides.components]]` needs `name` and `summary`".to_owned()
            ));
        }
        if !names.insert(c.name.as_str()) {
            return Err(bad(format!(
                "`[[provides.components]]` declares `{}` twice: give each component its own name",
                c.name
            )));
        }
        match (&c.structure, &c.file) {
            (Some(_), None) | (None, Some(_)) => {}
            _ => {
                return Err(bad(format!(
                    "`[[provides.components]]` `{}` needs exactly one of `structure` (inline) or `file` (a JSON file in the package)",
                    c.name
                )));
            }
        }
        if c.schema.as_ref().is_some_and(|s| !s.is_object()) {
            return Err(bad(format!(
                "`[[provides.components]]` `{}`: `schema` must be a JSON Schema object, like {{ type = \"object\" }}",
                c.name
            )));
        }
    }
    for p in &provides.placements {
        match (&p.component, &p.data) {
            (None, Some(_)) => {
                return Err(bad(format!(
                    "`[[provides.placements]]` `{}` has `data` but no `component`: name the component it fills",
                    p.id
                )));
            }
            (Some(c), _) if !names.contains(c.as_str()) => {
                return Err(bad(format!(
                    "`[[provides.placements]]` `{}` names component `{c}`, which this manifest does not declare: add a `[[provides.components]]` with `name = \"{c}\"`",
                    p.id
                )));
            }
            _ => {}
        }
        if let Some(DataSource::Host(v)) = &p.data
            && !DataSource::HOST_VALUES.contains(&v.as_str())
        {
            return Err(bad(format!(
                "`[[provides.placements]]` `{}` takes data from `{v}`, which the host does not hold: use {}, or `{{ file = \"…\" }}`",
                p.id,
                DataSource::HOST_VALUES.join(", ")
            )));
        }
    }
    for (name, a) in &provides.actions {
        match (&a.send, &a.command) {
            (Some(_), None) => {}
            (None, Some(cmd)) if cmd.starts_with('/') => {}
            (None, Some(cmd)) => {
                return Err(bad(format!(
                    "`[provides.actions.{name}]` has `command = \"{cmd}\"`: a command starts with `/`, like \"/{cmd}\""
                )));
            }
            _ => {
                return Err(bad(format!(
                    "`[provides.actions.{name}]` needs exactly one of `send = \"text\"` or `command = \"/cmd args\"`"
                )));
            }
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
             set a runtime (node, python, process…), or keep only components, placements, actions, keys, elements and skills",
            code.join(", ")
        )));
    }
    Ok(())
}

/// A placement reading a workspace file needs `[requires] read` over it.
fn validate_file_sources(
    file: &str,
    placements: &[PlacementDecl],
    read: Option<&Requirement>,
) -> Result<(), ManifestError> {
    for p in placements {
        let Some(DataSource::File { file: path }) = &p.data else {
            continue;
        };
        let covered = match read {
            Some(Requirement::Unqualified(true)) => true,
            Some(Requirement::Scoped(scope)) => scope.iter().any(|pat| {
                scope_matches(pat, path)
                    || scope_matches(
                        pat,
                        &format!("$WORKSPACE/{}", path.trim_start_matches("./")),
                    )
            }),
            _ => false,
        };
        if !covered {
            return Err(ManifestError::Invalid {
                file: file.to_owned(),
                message: format!(
                    "`[[provides.placements]]` `{}` reads `{path}`, but `[requires] read` does not cover it: add\n[requires]\nread = [\"$WORKSPACE/{path}\"]",
                    p.id
                ),
            });
        }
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

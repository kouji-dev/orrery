//! Discovery: **one pass** over extensions, skills, prompts and MCP servers
//! across the layers in force.
//!
//! One pass is not an optimisation. Four separate walks over the same tree can
//! disagree — a directory that appears between two of them ends up in one set
//! and not another — and §4.11 says that if it is in the model's visible set it
//! is in the manifest. So the walk is instrumented and every directory is read
//! exactly once, which is what `discover::one_pass` asserts.

use std::path::{Path, PathBuf};

use orrery_proto::Layer;

use crate::merge::IgnoredClaim;
use crate::provenance::Provenanced;

/// What kind of thing was discovered.
#[non_exhaustive]
#[derive(Copy, Clone, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum ItemKind {
    /// An extension.
    Extension,
    /// A skill.
    Skill,
    /// A prompt.
    Prompt,
    /// An MCP server.
    McpServer,
    /// An agent definition: a Markdown file (decisions 0013, 0021). Discovery
    /// reports where it is; the `agents` extension reads it.
    Agent,
}

impl ItemKind {
    /// The directory a layer keeps these in.
    #[must_use]
    pub const fn dir(self) -> &'static str {
        match self {
            ItemKind::Extension => "extensions",
            ItemKind::Skill => "skills",
            ItemKind::Prompt => "prompts",
            ItemKind::McpServer => "mcp",
            ItemKind::Agent => "agents",
        }
    }

    /// The config key that declares these by name.
    #[must_use]
    pub const fn key(self) -> &'static str {
        match self {
            ItemKind::Extension => "extensions",
            ItemKind::Skill => "skills",
            ItemKind::Prompt => "prompts",
            ItemKind::McpServer => "mcp_servers",
            ItemKind::Agent => "agents",
        }
    }

    /// The kinds, in a fixed order.
    #[must_use]
    pub const fn all() -> [ItemKind; 5] {
        [
            ItemKind::Extension,
            ItemKind::Skill,
            ItemKind::Prompt,
            ItemKind::McpServer,
            ItemKind::Agent,
        ]
    }
}

/// One thing discovery found.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Discovered {
    /// What it is.
    pub kind: ItemKind,
    /// Its name.
    pub name: String,
    /// Which layer contributed it.
    pub layer: Layer,
    /// Where it was found: a directory on disk, or the config file that named it.
    pub source: PathBuf,
}

/// What discovery produced.
///
/// This **is** the load ledger's input: what is in here is what the ledger
/// reports, and a thing in neither is not in the model's visible set.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct DiscoveryManifest {
    /// Extensions, in layer order.
    pub extensions: Vec<Discovered>,
    /// Skills.
    pub skills: Vec<Discovered>,
    /// Prompts.
    pub prompts: Vec<Discovered>,
    /// MCP servers.
    pub mcp_servers: Vec<Discovered>,
    /// Agent persona files (decision 0013), the closest layer's for a name.
    pub agents: Vec<Discovered>,
    /// What a person should be told about how things were declared: an old
    /// spelling that still works, with the one to write instead.
    pub notes: Vec<String>,
    /// Extensions turned off by `[extensions.<id>] enabled = false` (decision
    /// 0003), from any layer. Listed so `ext list` can say so; never loaded.
    pub disabled: Vec<Discovered>,
    /// Extension folders hidden by a closer copy of the same id (decision
    /// 0069 §2): the user's copy under a workspace's, a shipped one under
    /// either. Listed so `ext list` can show both; never loaded.
    pub shadowed: Vec<Discovered>,
}

impl DiscoveryManifest {
    /// Everything, in kind order.
    #[must_use]
    pub fn all(&self) -> Vec<&Discovered> {
        self.extensions
            .iter()
            .chain(&self.skills)
            .chain(&self.prompts)
            .chain(&self.mcp_servers)
            .chain(&self.agents)
            .collect()
    }

    /// Whether a name of a kind is in the manifest.
    #[must_use]
    pub fn has(&self, kind: ItemKind, name: &str) -> bool {
        self.of(kind).iter().any(|d| d.name == name)
    }

    /// One kind's list.
    #[must_use]
    pub fn of(&self, kind: ItemKind) -> &[Discovered] {
        match kind {
            ItemKind::Extension => &self.extensions,
            ItemKind::Skill => &self.skills,
            ItemKind::Prompt => &self.prompts,
            ItemKind::McpServer => &self.mcp_servers,
            ItemKind::Agent => &self.agents,
        }
    }

    fn push(&mut self, item: Discovered) {
        // A persona, and a skill folder: a config table naming a skill says
        // something about it and replaces nothing (decision 0117 §2).
        let closest_wins = item.kind == ItemKind::Agent
            || (item.kind == ItemKind::Skill && item.source.extension().is_none_or(|e| e == "md"));
        let list = match item.kind {
            ItemKind::Extension => &mut self.extensions,
            ItemKind::Skill => &mut self.skills,
            ItemKind::Prompt => &mut self.prompts,
            ItemKind::McpServer => &mut self.mcp_servers,
            ItemKind::Agent => &mut self.agents,
        };
        match list.iter_mut().find(|d| d.name == item.name) {
            None => list.push(item),
            // Roots come closest layer last, so a persona a workspace
            // defines replaces the user's of the same name (decision 0013);
            // it can still only narrow when spawned.
            Some(held) if closest_wins => *held = item,
            Some(_) => {}
        }
    }
}

/// How discovery reaches the filesystem.
///
/// A trait so a test can count what was read: "the filesystem is walked once"
/// is an assertion, not a hope.
pub trait Walk {
    /// The entries of a directory, or an empty list when it is not there.
    fn read_dir(&self, dir: &Path) -> Vec<PathBuf>;
}

/// The real filesystem.
#[derive(Copy, Clone, Debug, Default)]
pub struct FsWalk;

impl Walk for FsWalk {
    fn read_dir(&self, dir: &Path) -> Vec<PathBuf> {
        let Ok(entries) = std::fs::read_dir(dir) else {
            return Vec::new();
        };
        // A dot name is never an item: `.git`, or an install in flight
        // (`.<id>.new-<pid>`) that a crash left behind.
        let mut out: Vec<PathBuf> = entries
            .flatten()
            .filter(|e| !e.file_name().to_string_lossy().starts_with('.'))
            .map(|e| e.path())
            .collect();
        out.sort();
        out
    }
}

/// A file that was not loaded, and why.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Skipped {
    /// The file or directory.
    pub path: PathBuf,
    /// Which layer it would have been.
    pub layer: Layer,
    /// Why not, in words a person can act on.
    pub why: String,
}

/// How one discovered thing fared.
#[non_exhaustive]
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Status {
    /// It is in force.
    Loaded,
    /// It was found and not loaded.
    Skipped(String),
}

/// One line of the load ledger.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LedgerEntry {
    /// What it is.
    pub kind: ItemKind,
    /// Its name.
    pub name: String,
    /// Which layer.
    pub layer: Layer,
    /// How it fared.
    pub status: Status,
}

/// What the session will answer `query extensions` with.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct LoadLedger {
    /// One line per discovered thing.
    pub entries: Vec<LedgerEntry>,
    /// Config files that were not loaded at all.
    pub files: Vec<Skipped>,
    /// Trust claims a local layer made, which were dropped.
    pub claims: Vec<IgnoredClaim>,
}

impl LoadLedger {
    /// The files trust kept out.
    #[must_use]
    pub fn skipped_for_trust(&self) -> Vec<&Skipped> {
        self.files
            .iter()
            .filter(|s| s.why.contains("trust"))
            .collect()
    }

    /// The trust claims that were ignored.
    #[must_use]
    pub fn ignored_trust_claims(&self) -> &[IgnoredClaim] {
        &self.claims
    }

    /// The names the ledger reports as loaded, for one kind.
    #[must_use]
    pub fn loaded(&self, kind: ItemKind) -> Vec<&str> {
        self.entries
            .iter()
            .filter(|e| e.kind == kind && e.status == Status::Loaded)
            .map(|e| e.name.as_str())
            .collect()
    }

    /// Record everything a manifest holds as loaded.
    pub fn record(&mut self, manifest: &DiscoveryManifest) {
        for item in manifest.all() {
            self.entries.push(LedgerEntry {
                kind: item.kind,
                name: item.name.clone(),
                layer: item.layer,
                status: Status::Loaded,
            });
        }
    }
}

/// A directory one layer contributes items from.
#[derive(Clone, Debug)]
pub struct LayerRoot {
    /// Which layer.
    pub layer: Layer,
    /// The directory — `~/.orrery`, `<workspace>/.orrery`, and so on. For
    /// [`Layer::Shipped`] it is the `ORRERY_SHIPPED_DIR` folder itself, and holds
    /// extensions only.
    pub dir: PathBuf,
}

/// Skills from the shared folders: `<dir>/skills/*` under each of `roots`,
/// `.agents` folders, which hold nothing else Orrery reads (decision 0117 §2).
pub fn shared_skills(manifest: &mut DiscoveryManifest, roots: &[LayerRoot], walk: &dyn Walk) {
    for root in roots {
        for entry in walk.read_dir(&root.dir.join(ItemKind::Skill.dir())) {
            if let Some(name) = item_name(&entry) {
                manifest.push(Discovered {
                    kind: ItemKind::Skill,
                    name,
                    layer: root.layer,
                    source: entry,
                });
            }
        }
    }
}

/// One pass over the layers in force.
///
/// Every directory is read **once**: the layer's own directory, then each of
/// the four item directories under it. Names declared in configuration are
/// folded in from `values`, which has already been merged, so nothing is read
/// twice there either.
#[must_use]
pub fn discover(roots: &[LayerRoot], values: &Provenanced, walk: &dyn Walk) -> DiscoveryManifest {
    let mut manifest = DiscoveryManifest::default();

    for root in roots {
        if root.layer == Layer::Shipped {
            // A package is a folder; a loose file beside them is not one.
            for entry in walk.read_dir(&root.dir).into_iter().filter(|e| e.is_dir()) {
                if let Some(name) = item_name(&entry) {
                    manifest.push(Discovered {
                        kind: ItemKind::Extension,
                        name,
                        layer: root.layer,
                        source: entry,
                    });
                }
            }
            continue;
        }
        // One read of the layer directory, then one read per item directory
        // that it actually has. Nothing is read twice, and nothing is read
        // that does not exist.
        let present: Vec<PathBuf> = walk.read_dir(&root.dir);
        for kind in ItemKind::all() {
            let dir = root.dir.join(kind.dir());
            if !present.iter().any(|p| p == &dir) {
                continue;
            }
            for entry in walk.read_dir(&dir) {
                // A persona is a Markdown file; anything else there is not one.
                if kind == ItemKind::Agent && entry.extension().is_none_or(|e| e != "md") {
                    continue;
                }
                if let Some(name) = item_name(&entry) {
                    let item = Discovered {
                        kind,
                        name,
                        layer: root.layer,
                        source: entry,
                    };
                    // Plan 20 T6, decision 0069 §2: a closer extension
                    // folder shadows a further one of the same id, which is
                    // kept in `shadowed`. Only a folder does — a config table
                    // names an extension, it does not replace it.
                    match manifest
                        .extensions
                        .iter_mut()
                        .find(|d| kind == ItemKind::Extension && d.name == item.name)
                    {
                        // An older first run wrote `runtime = "native"`, which
                        // nothing runs any more (decision 0066 §1): it must not
                        // hide the package that replaced it.
                        Some(held) if is_native(&item.source) => {
                            manifest.notes.push(format!(
                                "{} is a stale native package hiding `{}` at {}; `orrery remove {}` clears it",
                                item.source.display(),
                                item.name,
                                held.source.display(),
                                item.name
                            ));
                            manifest.shadowed.push(item);
                        }
                        Some(held) => manifest.shadowed.push(std::mem::replace(held, item)),
                        None => manifest.push(item),
                    }
                }
            }
        }
    }

    // Declared by name in configuration, closest layer first.
    for kind in ItemKind::all() {
        let key = kind.key();
        // Personas come from files only; `[extensions.agents] dirs`
        // adds folders, read by the extension itself.
        if kind == ItemKind::Agent {
            continue;
        }
        if kind == ItemKind::McpServer {
            for full in values.keys_under(key) {
                let Some(rest) = full.strip_prefix(&format!("{key}.")) else {
                    continue;
                };
                let name = rest.split('.').next().unwrap_or(rest).to_owned();
                if let Some(slot) = values.winner(full) {
                    manifest.push(Discovered {
                        kind,
                        name,
                        layer: slot.origin.layer,
                        source: slot.origin.file.clone(),
                    });
                }
            }
            continue;
        }
        // `[extensions.<id>]` tables (decision 0010): the table declares it,
        // and whatever is inside are its parameters.
        if kind == ItemKind::Extension {
            let mut seen = std::collections::BTreeSet::new();
            for full in values.keys_under(key) {
                let Some(rest) = full.strip_prefix(&format!("{key}.")) else {
                    continue;
                };
                let name = rest.split('.').next().unwrap_or(rest).to_owned();
                if !seen.insert(name.clone()) {
                    continue;
                }
                if let Some(slot) = values.winner(full) {
                    manifest.push(Discovered {
                        kind,
                        name,
                        layer: slot.origin.layer,
                        source: slot.origin.file.clone(),
                    });
                }
            }
            let listed = values.strings(key);
            if !listed.is_empty() {
                let tables: Vec<String> =
                    listed.iter().map(|n| format!("[extensions.{n}]")).collect();
                manifest.notes.push(format!(
                    "`extensions = [...]` still works this release; write {} instead",
                    tables.join(" ")
                ));
            }
        }
        if let Some(slot) = values.winner(key) {
            for name in values.strings(key) {
                manifest.push(Discovered {
                    kind,
                    name,
                    layer: slot.origin.layer,
                    source: slot.origin.file.clone(),
                });
            }
        }
    }

    // `enabled = false` turns an id off in every layer, the shipped copy and an
    // install alike (decision 0003: the key is the setup). A config table that
    // names it is not a package, so only a folder is kept as disabled.
    for d in &manifest.extensions {
        let key = format!("extensions.{}.enabled", d.name);
        let note = format!(
            "`[extensions.{}] enabled` must be `true` or `false`; the extension stays on",
            d.name
        );
        if values.winner(&key).is_some()
            && values.bool(&key).is_none()
            && !manifest.notes.contains(&note)
        {
            manifest.notes.push(note);
        }
    }
    let (off, on): (Vec<Discovered>, Vec<Discovered>) = std::mem::take(&mut manifest.extensions)
        .into_iter()
        .partition(|d| values.bool(&format!("extensions.{}.enabled", d.name)) == Some(false));
    manifest.extensions = on;
    manifest.disabled = off.into_iter().filter(|d| d.source.is_dir()).collect();

    manifest
}

/// Whether a package folder's `orrery.toml` says `runtime = "native"`.
fn is_native(dir: &Path) -> bool {
    std::fs::read_to_string(dir.join("orrery.toml"))
        .ok()
        .and_then(|text| text.parse::<toml::Table>().ok())
        .and_then(|t| {
            t.get("extension")?
                .get("runtime")?
                .as_str()
                .map(|r| r == "native")
        })
        .unwrap_or(false)
}

/// A directory's name, or a file's stem.
fn item_name(path: &Path) -> Option<String> {
    if path.is_dir() {
        return path.file_name().map(|n| n.to_string_lossy().into_owned());
    }
    path.file_stem().map(|n| n.to_string_lossy().into_owned())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::RefCell;

    use crate::layer::LayerFile;

    /// A walker that records every directory it is asked for, so "walked once"
    /// is an assertion rather than a hope.
    #[derive(Default)]
    struct Counting {
        inner: FsWalk,
        seen: RefCell<Vec<PathBuf>>,
    }

    impl Walk for Counting {
        fn read_dir(&self, dir: &Path) -> Vec<PathBuf> {
            self.seen.borrow_mut().push(dir.to_path_buf());
            self.inner.read_dir(dir)
        }
    }

    fn fixture() -> (tempfile::TempDir, PathBuf) {
        let dir = tempfile::tempdir().expect("a temp dir");
        let root = dunce::canonicalize(dir.path()).unwrap().join(".orrery");
        for (sub, name) in [
            ("extensions", "git"),
            ("skills", "review-checklist"),
            ("prompts", "triage"),
            ("mcp", "ripgrep"),
        ] {
            std::fs::create_dir_all(root.join(sub).join(name)).unwrap();
        }
        std::fs::create_dir_all(root.join("agents")).unwrap();
        std::fs::write(
            root.join("agents/code-reviewer.md"),
            "---\nname: code-reviewer\n---\n",
        )
        .unwrap();
        std::fs::write(root.join("agents/notes.txt"), "not a persona").unwrap();
        // A directory discovery must not wander into.
        std::fs::create_dir_all(root.join("extensions/git/src")).unwrap();
        (dir, root)
    }

    fn values(text: &str) -> Provenanced {
        let file = LayerFile::new(Layer::Workspace, "config.toml", text);
        crate::merge::merge(&[file])
            .expect("the fixture parses")
            .values
    }

    #[test]
    fn one_pass() {
        let (_guard, root) = fixture();
        let roots = vec![LayerRoot {
            layer: Layer::Workspace,
            dir: root.clone(),
        }];
        let walk = Counting::default();
        let manifest = discover(&roots, &Provenanced::new(), &walk);

        // All four kinds, from one traversal.
        assert_eq!(manifest.extensions.len(), 1, "{manifest:?}");
        assert!(manifest.has(ItemKind::Extension, "git"));
        assert!(manifest.has(ItemKind::Skill, "review-checklist"));
        assert!(manifest.has(ItemKind::Prompt, "triage"));
        assert!(manifest.has(ItemKind::McpServer, "ripgrep"));
        assert!(manifest.has(ItemKind::Agent, "code-reviewer"));
        assert_eq!(
            manifest.agents.len(),
            1,
            "only Markdown files: {:?}",
            manifest.agents
        );

        let seen = walk.seen.borrow().clone();
        let mut unique = seen.clone();
        unique.sort();
        unique.dedup();
        assert_eq!(
            seen.len(),
            unique.len(),
            "no directory is read twice: {seen:?}"
        );
        assert_eq!(
            seen.len(),
            6,
            "the layer directory and its five item directories, and nothing else: {seen:?}"
        );
        assert!(
            !seen.iter().any(|p| p.ends_with("src")),
            "discovery does not descend into an item: {seen:?}"
        );
    }

    #[test]
    fn manifest_matches_the_ledger() {
        let (_guard, root) = fixture();
        let roots = vec![LayerRoot {
            layer: Layer::Workspace,
            dir: root,
        }];
        let values = values("extensions = [\"lsp\"]\n[mcp_servers.github]\ncommand = \"gh\"\n");
        let manifest = discover(&roots, &values, &FsWalk);

        let mut ledger = LoadLedger::default();
        ledger.record(&manifest);

        // §4.11: if it is in the model's visible set, it is in the manifest —
        // and what the ledger reports is exactly that set, no more and no less.
        for kind in ItemKind::all() {
            let in_manifest: Vec<&str> =
                manifest.of(kind).iter().map(|d| d.name.as_str()).collect();
            assert_eq!(ledger.loaded(kind), in_manifest, "{kind:?}");
        }
        assert!(manifest.has(ItemKind::Extension, "lsp"), "declared by name");
        assert!(manifest.has(ItemKind::Extension, "git"), "found on disk");
        assert!(manifest.has(ItemKind::McpServer, "github"));
        assert_eq!(ledger.entries.len(), manifest.all().len());
    }

    /// Decision 0013: the same persona in two layers — the closest (the
    /// workspace, walked last) wins.
    #[test]
    fn the_closest_layers_persona_wins() {
        let dir = tempfile::tempdir().unwrap();
        let base = dunce::canonicalize(dir.path()).unwrap();
        let (user, ws) = (base.join("home/.orrery"), base.join("ws/.orrery"));
        for root in [&user, &ws] {
            std::fs::create_dir_all(root.join("agents")).unwrap();
            std::fs::write(root.join("agents/reviewer.md"), "x").unwrap();
        }
        let roots = vec![
            LayerRoot {
                layer: Layer::User,
                dir: user,
            },
            LayerRoot {
                layer: Layer::Workspace,
                dir: ws.clone(),
            },
        ];
        let manifest = discover(&roots, &Provenanced::new(), &FsWalk);
        assert_eq!(manifest.agents.len(), 1);
        assert_eq!(manifest.agents[0].layer, Layer::Workspace);
        assert_eq!(manifest.agents[0].source, ws.join("agents/reviewer.md"));
    }

    /// Decision 0066 open question 2, plan 20 T6: shipped extensions come
    /// first in layer order, and an installed one of the same id — user or
    /// workspace — takes its place. Only extensions are read from there.
    #[test]
    fn an_installed_extension_shadows_a_shipped_one() {
        let dir = tempfile::tempdir().unwrap();
        let base = dunce::canonicalize(dir.path()).unwrap();
        let shipped = base.join("bin/extensions");
        let (user, ws) = (base.join("home/.orrery"), base.join("ws/.orrery"));
        for id in ["git", "lsp", "theme"] {
            std::fs::create_dir_all(shipped.join(id)).unwrap();
        }
        std::fs::create_dir_all(user.join("extensions/lsp")).unwrap();
        std::fs::create_dir_all(ws.join("extensions/theme")).unwrap();
        // A loose file is not a package.
        std::fs::write(shipped.join("README.md"), "x").unwrap();

        let roots = vec![
            LayerRoot {
                layer: Layer::Shipped,
                dir: shipped.clone(),
            },
            LayerRoot {
                layer: Layer::User,
                dir: user.clone(),
            },
            LayerRoot {
                layer: Layer::Workspace,
                dir: ws.clone(),
            },
        ];
        let values = values(
            "[extensions.git]
x = 1
",
        );
        let manifest = discover(&roots, &values, &FsWalk);

        let got: Vec<(&str, Layer, &Path)> = manifest
            .extensions
            .iter()
            .map(|d| (d.name.as_str(), d.layer, d.source.as_path()))
            .collect();
        assert_eq!(
            got,
            vec![
                ("git", Layer::Shipped, shipped.join("git").as_path()),
                ("lsp", Layer::User, user.join("extensions/lsp").as_path()),
                (
                    "theme",
                    Layer::Workspace,
                    ws.join("extensions/theme").as_path()
                ),
            ],
            "a config table does not shadow; an install does"
        );
    }

    /// Decision 0003: `[extensions.<id>] enabled = false` lists a shipped
    /// extension as disabled, from any layer, and it is not loaded. A later
    /// layer's `true` turns it back on.
    #[test]
    fn a_disabled_extension_is_listed_and_not_loaded() {
        let dir = tempfile::tempdir().unwrap();
        let base = dunce::canonicalize(dir.path()).unwrap();
        let shipped = base.join("bin/extensions");
        let (user, ws) = (base.join("home/.orrery"), base.join("ws/.orrery"));
        for id in ["git", "lsp"] {
            std::fs::create_dir_all(shipped.join(id)).unwrap();
        }
        let roots = vec![
            LayerRoot {
                layer: Layer::Shipped,
                dir: shipped.clone(),
            },
            LayerRoot {
                layer: Layer::User,
                dir: user,
            },
            LayerRoot {
                layer: Layer::Workspace,
                dir: ws,
            },
        ];
        let values = values("[extensions.git]\nenabled = false\n");
        let manifest = discover(&roots, &values, &FsWalk);

        let loaded: Vec<&str> = manifest
            .extensions
            .iter()
            .map(|d| d.name.as_str())
            .collect();
        assert_eq!(loaded, vec!["lsp"], "{manifest:?}");
        assert_eq!(manifest.disabled.len(), 1, "{manifest:?}");
        assert_eq!(manifest.disabled[0].name, "git");
        assert_eq!(manifest.disabled[0].layer, Layer::Shipped);
        assert!(manifest.notes.is_empty(), "{:?}", manifest.notes);
    }

    /// Plan 39, decision 0066 §1: a `runtime = "native"` package an older
    /// first run left in the user layer does not hide the shipped process
    /// package of the same id, and the person is told how to clear it.
    #[test]
    fn a_stale_native_package_does_not_shadow_a_shipped_one() {
        let dir = tempfile::tempdir().unwrap();
        let base = dunce::canonicalize(dir.path()).unwrap();
        let shipped = base.join("bin/extensions");
        let user = base.join("home/.orrery");
        let stale = user.join("extensions/ratatui");
        std::fs::create_dir_all(shipped.join("ratatui")).unwrap();
        std::fs::write(
            shipped.join("ratatui/orrery.toml"),
            "[extension]
name = \"ratatui\"
runtime = \"process\"
",
        )
        .unwrap();
        std::fs::create_dir_all(&stale).unwrap();
        std::fs::write(
            stale.join("orrery.toml"),
            "[extension]
name = \"ratatui\"
runtime = \"native\"
",
        )
        .unwrap();

        let roots = vec![
            LayerRoot {
                layer: Layer::Shipped,
                dir: shipped.clone(),
            },
            LayerRoot {
                layer: Layer::User,
                dir: user,
            },
        ];
        let manifest = discover(&roots, &Provenanced::new(), &FsWalk);

        assert_eq!(manifest.extensions.len(), 1, "{manifest:?}");
        assert_eq!(manifest.extensions[0].layer, Layer::Shipped);
        assert_eq!(manifest.extensions[0].source, shipped.join("ratatui"));
        assert_eq!(manifest.notes.len(), 1, "{:?}", manifest.notes);
        let note = &manifest.notes[0];
        let slashes = |s: &str| s.replace('\\', "/");
        assert!(
            slashes(note).contains(&slashes(&stale.display().to_string())),
            "{note}"
        );
        assert!(note.contains("orrery remove ratatui"), "{note}");
    }

    /// Decision 0069 §2: a workspace copy of an id is used, and the user's
    /// copy it hides is kept in `shadowed` so a listing can show both.
    #[test]
    fn a_workspace_copy_keeps_the_user_copy_as_shadowed() {
        let dir = tempfile::tempdir().unwrap();
        let base = dunce::canonicalize(dir.path()).unwrap();
        let (user, ws) = (base.join("home/.orrery"), base.join("ws/.orrery"));
        std::fs::create_dir_all(user.join("extensions/git")).unwrap();
        std::fs::create_dir_all(ws.join("extensions/git")).unwrap();
        let roots = vec![
            LayerRoot {
                layer: Layer::User,
                dir: user.clone(),
            },
            LayerRoot {
                layer: Layer::Workspace,
                dir: ws.clone(),
            },
        ];
        let manifest = discover(&roots, &Provenanced::new(), &FsWalk);

        assert_eq!(manifest.extensions.len(), 1, "{manifest:?}");
        assert_eq!(manifest.extensions[0].layer, Layer::Workspace);
        assert_eq!(manifest.extensions[0].source, ws.join("extensions/git"));
        assert_eq!(manifest.shadowed.len(), 1, "{manifest:?}");
        assert_eq!(manifest.shadowed[0].layer, Layer::User);
        assert_eq!(manifest.shadowed[0].source, user.join("extensions/git"));
    }
}

/// Skills an extension ships (decision 0128): each name its `orrery.toml` lists in
/// `[provides] skills`, at `<package>/skills/<name>/SKILL.md`. Added after every
/// other source and only where no skill has the name yet, so a person's or a
/// project's skill of the same name always wins. `off` says an extension is turned
/// off; it then gives none.
pub fn extension_skills(manifest: &mut DiscoveryManifest, off: &dyn Fn(&str) -> bool) {
    let found: Vec<Discovered> = manifest
        .extensions
        .iter()
        .filter(|e| !off(&e.name))
        .flat_map(|e| {
            let declared = std::fs::read_to_string(e.source.join("orrery.toml"))
                .ok()
                .and_then(|t| t.parse::<toml::Table>().ok())
                .and_then(|t| t.get("provides")?.get("skills")?.as_array().cloned())
                .unwrap_or_default();
            declared
                .into_iter()
                .filter_map(|v| v.as_str().map(str::to_owned))
                .filter(|name| {
                    e.source
                        .join("skills")
                        .join(name)
                        .join("SKILL.md")
                        .is_file()
                })
                .map(|name| Discovered {
                    kind: ItemKind::Skill,
                    source: e.source.join("skills").join(&name),
                    name,
                    layer: e.layer,
                })
                .collect::<Vec<_>>()
        })
        .collect();
    for skill in found {
        if !manifest.skills.iter().any(|s| s.name == skill.name) {
            manifest.skills.push(skill);
        }
    }
}

#[cfg(test)]
mod extension_skill_tests {
    use super::*;

    /// Decision 0128: an extension's declared skills join the index, after every other
    /// source: a person's skill of the same name wins; an undeclared folder and a
    /// turned-off extension give none.
    #[test]
    fn an_extension_ships_its_declared_skills_and_yours_win() {
        let dir = tempfile::tempdir().unwrap();
        let pkg = dir.path().join("builtin");
        for name in ["create-mod", "stray", "review"] {
            std::fs::create_dir_all(pkg.join("skills").join(name)).unwrap();
            std::fs::write(
                pkg.join("skills").join(name).join("SKILL.md"),
                format!("---\nname: {name}\ndescription: d\n---\nbody\n"),
            )
            .unwrap();
        }
        std::fs::write(
            pkg.join("orrery.toml"),
            "[provides]\nskills = [\"create-mod\", \"review\"]\n",
        )
        .unwrap();
        let mine = dir.path().join("mine/review");
        let base = || {
            let mut m = DiscoveryManifest::default();
            m.extensions.push(Discovered {
                kind: ItemKind::Extension,
                name: "builtin".into(),
                layer: Layer::Shipped,
                source: pkg.clone(),
            });
            m.skills.push(Discovered {
                kind: ItemKind::Skill,
                name: "review".into(),
                layer: Layer::User,
                source: mine.clone(),
            });
            m
        };
        let mut m = base();
        extension_skills(&mut m, &|_| false);
        let names: Vec<(&str, &Path)> = m
            .skills
            .iter()
            .map(|s| (s.name.as_str(), s.source.as_path()))
            .collect();
        assert_eq!(
            names,
            [
                ("review", mine.as_path()),
                ("create-mod", pkg.join("skills/create-mod").as_path())
            ]
        );
        let mut off = base();
        extension_skills(&mut off, &|id| id == "builtin");
        assert_eq!(off.skills.len(), 1, "a turned-off extension gives none");
    }
}

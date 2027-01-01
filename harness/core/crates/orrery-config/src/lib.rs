//! The five configuration layers, their TOML merge, provenance, profiles and trust gating.
//!
//! # The startup order is the design
//!
//! Fixed, one-directional, and the whole point:
//!
//! 1. Read the **managed, organisation and user** layers. They need no trust
//!    decision — the developer or the administrator wrote them.
//! 2. Resolve **trust** from those layers alone, plus the stored answer for
//!    this path. An untrusted workspace stops here and the session runs with
//!    user-level config only.
//! 3. **Discover** — one pass over extensions, skills, prompts and MCP servers
//!    across the layers now in force.
//! 4. **Load and validate**: agent parameter schemas, role bindings, singleton
//!    conflicts. A failure here names the file and the line.
//! 5. Fire `session.start`.
//!
//! An extension therefore cannot influence the trust decision that governs
//! whether it loads, and a project cannot vote itself trusted.
//!
//! Implementation plan: `harness/docs/plans/10-config-layers.md`

#![deny(missing_docs)]
#![forbid(unsafe_code)]

mod accounts;
pub mod ade;
pub mod atomic;
pub mod attach;
pub mod cloud;
pub mod discover;
pub mod edit;
pub mod error;
pub mod explain;
pub mod import;
pub mod journal;
mod kept;
pub mod keys;
pub mod layer;
pub mod limits;
pub mod merge;
pub mod node;
pub mod placements;
pub mod profile;
pub mod provenance;
pub mod session;
pub mod skills_install;
pub mod tls;
pub mod trust;
pub mod validate;

use std::path::{Path, PathBuf};

use orrery_platform::{Os, Paths};
use orrery_policy::ResolvedRules;
use orrery_proto::Layer;

pub use discover::{
    Discovered, DiscoveryManifest, FsWalk, ItemKind, LayerRoot, LedgerEntry, LoadLedger, Skipped,
    Status, Walk,
};
pub use edit::UserConfig;
pub use error::ConfigError;
pub use explain::Explanation;
pub use import::{ImportFn, Imported, ImporterDef, Importers};
pub use layer::{CONFIG_DIR, CONFIG_FILE, ConfigPaths, LayerFile};
pub use limits::Limits;
pub use merge::{
    DEFAULT_PERMISSIONS, DEFAULT_PERMISSIONS_SOURCE, IgnoredClaim, MergeReport, Relaxation,
};
pub use placements::Placements;
pub use profile::{AgentDef, Assembled, Profile, Shorthand};
pub use provenance::{Fold, Origin, Provenanced, Slot};
pub use trust::{TrustDecision, TrustSource, TrustState, TrustStore};
pub use validate::Validation;

/// One step of the startup order, recorded as it runs.
#[non_exhaustive]
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum Step {
    /// 1 · the managed, organisation and user layers.
    Base,
    /// 2 · the trust decision.
    Trust,
    /// 3 · one discovery pass.
    Discover,
    /// 4 · load and validate.
    Validate,
    /// 5 · `session.start`.
    SessionStart,
}

impl Step {
    /// The order, which every run follows.
    #[must_use]
    pub const fn order() -> [Step; 5] {
        [
            Step::Base,
            Step::Trust,
            Step::Discover,
            Step::Validate,
            Step::SessionStart,
        ]
    }
}

/// What [`resolve`] is handed.
pub struct StartupCtx {
    /// Where the layers live.
    pub paths: ConfigPaths,
    /// The profile to assemble, when one was asked for.
    pub profile: Option<String>,
    /// A fresh trust answer from the bootstrap surface, to be stored.
    ///
    /// Open question 2, decided: the decision is rendered by a **minimal
    /// bootstrap surface on the control channel**, before any extension has
    /// loaded, and the answer arrives here. `resolve` never prompts: it is
    /// handed an answer or it is not, because a function that can block on a
    /// human cannot be the fixed first thing a session does.
    pub answer: Option<bool>,
    /// How discovery reaches the filesystem.
    pub walk: Box<dyn Walk>,
}

impl StartupCtx {
    /// A context over some paths, with the real filesystem.
    #[must_use]
    pub fn new(paths: ConfigPaths) -> Self {
        Self {
            paths,
            profile: None,
            answer: None,
            walk: Box::new(FsWalk),
        }
    }

    /// Assemble a named profile.
    #[must_use]
    pub fn with_profile(mut self, name: impl Into<String>) -> Self {
        self.profile = Some(name.into());
        self
    }

    /// Carry an answer from the bootstrap surface.
    #[must_use]
    pub fn with_answer(mut self, trusted: bool) -> Self {
        self.answer = Some(trusted);
        self
    }

    /// Use a different walker — a counting one, in tests.
    #[must_use]
    pub fn with_walk(mut self, walk: Box<dyn Walk>) -> Self {
        self.walk = walk;
        self
    }
}

impl std::fmt::Debug for StartupCtx {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("StartupCtx")
            .field("paths", &self.paths)
            .field("profile", &self.profile)
            .field("answer", &self.answer)
            .finish_non_exhaustive()
    }
}

/// One effective configuration, and proof of where every value came from.
#[derive(Debug)]
pub struct ResolvedConfig {
    /// The profile in force.
    pub profile: Profile,
    /// Every value carries its layer, file and line.
    pub values: Provenanced,
    /// Whether the local layers loaded.
    pub trust: TrustState,
    /// Why trust was decided that way.
    pub trust_why: TrustDecision,
    /// What the ledger reports.
    pub manifest: DiscoveryManifest,
    /// What the session will answer `query extensions` with.
    pub ledger: LoadLedger,
    /// The layers actually in force.
    pub layers: Vec<LayerFile>,
    /// Attempts to relax a managed deny.
    pub relaxations: Vec<Relaxation>,
    /// The compiled rules those layers make.
    pub rules: ResolvedRules,
    /// What validation had to say.
    pub validation: Validation,
    /// The `[limits]` in force (decision 0077).
    pub limits: Limits,
    /// Where surfaces go and which chrome is shown (decisions 0087 to 0089).
    pub placements: Placements,
    /// The workspace root everything resolved against.
    pub root: PathBuf,
    steps: Vec<Step>,
}

impl ResolvedConfig {
    /// Whether the workspace's own layer loads: the folder is a project and the person trusts it. The one
    /// question every reader of `<workspace>/.orrery` asks first (its config, its extensions).
    #[must_use]
    pub fn loads_workspace_layer(&self) -> bool {
        self.trust.is_trusted() && self.trust_why.source != TrustSource::NoProject
    }
    /// Build the kernel's inputs from the profile in force.
    ///
    /// # Errors
    ///
    /// When a rule does not parse or a pattern does not compile.
    pub fn assemble(&self) -> Result<Assembled, ConfigError> {
        profile::assemble(&self.profile, &self.root, &self.layers)
    }

    /// The rules in force, compiled again from the layers that produced them.
    ///
    /// The same set as [`rules`](Self::rules), as an owned value a caller can
    /// hand to a [`PolicyEngine`](orrery_policy::PolicyEngine) of its own —
    /// which is what the composition root does, so that the engine a turn
    /// dispatches through is the engine `permissions explain` reads.
    ///
    /// # Errors
    ///
    /// When a rule does not parse or a pattern does not compile.
    pub fn policy(&self) -> Result<ResolvedRules, ConfigError> {
        merge::policy(&self.root, &self.layers)
    }

    /// The same, with the profile in force folded in.
    ///
    /// Use this wherever `--profile` is honoured: a profile's permission
    /// shorthands are rules, and a run under one must dispatch through them.
    ///
    /// # Errors
    ///
    /// When a rule does not parse or a pattern does not compile.
    pub fn rules_in_force(&self) -> Result<ResolvedRules, ConfigError> {
        profile::rules(&self.profile, &self.root, &self.layers)
    }

    /// Where one key's value came from, and what it beat.
    ///
    /// Reads the profile in force as the overlay it is: with `--profile review`
    /// and `model` set under `[profile.review]`, asking about `model` answers
    /// from there and says so. A key that already names a profile is taken
    /// literally.
    #[must_use]
    pub fn explain(&self, key: &str) -> Explanation {
        explain::explain_in(&self.values, key, Some(self.profile.name.as_str()))
    }

    /// The same, ignoring the profile overlay: the raw dotted path only.
    #[must_use]
    pub fn explain_raw(&self, key: &str) -> Explanation {
        explain::explain(&self.values, key)
    }

    /// `extensions.<id>.maxUsd` in micro-USD, `None` when no limit is set.
    ///
    /// # Errors
    ///
    /// When the value is not a finite, non-negative number of dollars.
    pub fn extension_max_micro_usd(&self, id: &str) -> Result<Option<u64>, ConfigError> {
        limits::extension_max_micro_usd(&self.values, id)
    }

    /// `[keys]`: each key, as written, bound to the command it runs
    /// (decision 0083 §4) — `"ctrl+g" = "git.status"`. It overrides what an
    /// extension's manifest binds; `""` unbinds the key.
    ///
    /// # Errors
    ///
    /// A value that is not a string, or one of the host's reserved keys
    /// (Esc, ^C, ^D, Enter, Tab), naming the file and line.
    pub fn keys(&self) -> Result<std::collections::BTreeMap<String, String>, ConfigError> {
        let mut out = std::collections::BTreeMap::new();
        for key in self.values.keys_under("keys") {
            let Some(slot) = self.values.winner(key) else {
                continue;
            };
            let name = key["keys.".len()..].trim_matches('"').to_owned();
            if let Some(reserved) = orrery_proto::ui::reserved_key(&name) {
                return Err(ConfigError::invalid(
                    &slot.origin.file,
                    slot.origin.line,
                    format!(
                        "`[keys] \"{name}\"` binds {reserved}, which is the host's; pick another key"
                    ),
                ));
            }
            let Some(command) = slot.value.as_str() else {
                return Err(ConfigError::invalid(
                    &slot.origin.file,
                    slot.origin.line,
                    format!(
                        "`[keys] \"{name}\"` must be a command name, got {}",
                        slot.value
                    ),
                ));
            };
            out.insert(name, command.trim_start_matches('/').to_owned());
        }
        Ok(out)
    }

    /// The value in force for `key` among the layers that are the person's or
    /// their organisation's: what a repository wrote is skipped.
    fn personal(&self, key: &str) -> Option<&provenance::Slot> {
        self.values.all(key).iter().find(|s| {
            matches!(
                s.origin.layer,
                orrery_proto::Layer::Managed | orrery_proto::Layer::Org | orrery_proto::Layer::User
            )
        })
    }

    /// `[registry] autoUpdate`: whether a start updates Orrery's own extensions
    /// to this Orrery's version (decision 0121). `true` when unset.
    ///
    /// # Errors
    ///
    /// A value that is not a boolean, naming the file, the line and the fix.
    pub fn auto_update(&self) -> Result<bool, ConfigError> {
        let Some(slot) = self.personal("registry.autoUpdate") else {
            return Ok(true);
        };
        slot.value.as_bool().ok_or_else(|| {
            ConfigError::invalid(
                &slot.origin.file,
                slot.origin.line,
                format!(
                    "`[registry] autoUpdate`: must be true or false; got {}",
                    slot.value
                ),
            )
        })
    }

    /// `[registry] extensionSources`: folders of extension folders
    /// (`<id>/orrery.toml`, as `pnpm orrery:build` stages them) that Orrery's
    /// own extensions install and list from instead of `orrery-releases`.
    /// Read from the user, organisation or managed layer only: a workspace,
    /// trusted or not, could otherwise place its own copy of an Orrery
    /// extension in `~/.orrery/extensions`, trusted in every project.
    /// `None` when unset or empty. Each entry is absolute or starts with `~/`.
    ///
    /// # Errors
    ///
    /// A value that is not a list of strings, a relative path, or one that is
    /// not a folder, naming the file, the line and the fix.
    pub fn extension_sources(&self) -> Result<Option<Vec<PathBuf>>, ConfigError> {
        let Some(slot) = self.personal("registry.extensionSources") else {
            return Ok(None);
        };
        let bad = |message: String| {
            ConfigError::invalid(
                &slot.origin.file,
                slot.origin.line,
                format!("`[registry] extensionSources`: {message}"),
            )
        };
        let items = slot.value.as_array().ok_or_else(|| {
            bad(format!(
                "must be a list of folders, e.g. [\"~/orrery/target/debug/extensions\"]; got {}",
                slot.value
            ))
        })?;
        let home = Os::home();
        let mut out = Vec::new();
        for item in items {
            let text = item
                .as_str()
                .ok_or_else(|| bad(format!("each entry is a folder path in quotes; got {item}")))?;
            let path = match (text.strip_prefix("~/").or(text.strip_prefix("~\\")), &home) {
                (Some(rest), Some(home)) => home.join(rest),
                _ if text == "~" => home.clone().unwrap_or_default(),
                _ => PathBuf::from(text),
            };
            if !path.is_absolute() {
                return Err(bad(format!(
                    "`{text}` is relative; write an absolute path or one starting with `~/`"
                )));
            }
            if !path.is_dir() {
                return Err(bad(format!(
                    "`{text}` is not a folder ({}); run `pnpm orrery:build` to stage the \
                     extensions there, or remove it from the list",
                    path.display()
                )));
            }
            out.push(path);
        }
        Ok((!out.is_empty()).then_some(out))
    }

    /// The startup steps, in the order they ran.
    #[must_use]
    pub fn steps(&self) -> &[Step] {
        &self.steps
    }
}

/// Resolve the layers into one effective configuration.
///
/// Runs the five steps in [`Step::order`], every time, including when trust
/// fails at step 2 — steps 3 to 5 then run with the reduced layer set rather
/// than being skipped, because a session with user-level config is still a
/// session and still has to report what it loaded.
///
/// # Errors
///
/// When a layer does not parse, a rule does not compile, or validation fails.
/// Every such error names the file and the line.
pub fn resolve(ctx: &StartupCtx) -> Result<ResolvedConfig, ConfigError> {
    let mut steps = Vec::new();

    // 1 · the layers that need no trust decision.
    steps.push(Step::Base);
    let base_files = ctx.paths.collect_base()?;
    let base = merge::merge(&base_files)?;

    // 2 · trust, from those layers alone plus the stored answer.
    steps.push(Step::Trust);
    let is_project = ctx.paths.is_project();
    let mut store = match &ctx.paths.user_dir {
        Some(dir) if is_project => Some(TrustStore::open(dir, &ctx.paths.workspace_root)?),
        Some(dir) => Some(TrustStore::open_outside_project(dir)?),
        None => None,
    };
    if let (Some(store), Some(answer)) = (store.as_mut(), ctx.answer.filter(|_| is_project)) {
        store.record(&ctx.paths.workspace_root, answer)?;
    }
    let decision = if is_project {
        trust::decide(&base.values, store.as_ref(), &ctx.paths.workspace_root)
    } else {
        // Not a refusal to start. There is no project here, so there are no
        // local layers, and a decision about loading them has nothing to
        // decide: withholding nothing is what being trusted looks like.
        TrustDecision {
            state: TrustState::Trusted,
            source: TrustSource::NoProject,
            why: format!(
                "`{}` holds your user directory, so there is no project here and no workspace layers to load",
                ctx.paths.workspace_root.display()
            ),
        }
    };

    let mut ledger = LoadLedger::default();
    let mut layers = base_files;
    let local = ctx.paths.collect_local()?;
    if decision.state.is_trusted() {
        layers.extend(local);
    } else {
        for file in &local {
            ledger.files.push(Skipped {
                path: file.path.clone(),
                layer: file.layer,
                why: format!(
                    "not loaded: {} is not trusted ({})",
                    ctx.paths.workspace_root.display(),
                    decision.why
                ),
            });
        }
    }

    let merged = merge::merge(&layers)?;
    ledger.claims = merged.ignored_trust_claims.clone();
    let rules = merge::policy(&ctx.paths.workspace_root, &layers)?;

    // 3 · one discovery pass over the layers now in force.
    steps.push(Step::Discover);
    let roots = layer_roots(ctx, decision.state);
    let mut manifest = discover::discover(&roots, &merged.values, ctx.walk.as_ref());
    discover::shared_skills(
        &mut manifest,
        &shared_skill_roots(ctx, decision.state),
        ctx.walk.as_ref(),
    );
    // What installed extensions ship (decision 0128), after everything a person wrote.
    discover::extension_skills(&mut manifest, &|id| {
        merged
            .values
            .winner(&format!("extensions.{id}.enabled"))
            .is_some_and(|slot| slot.value.as_bool() == Some(false))
    });
    ledger.record(&manifest);

    // 4 · load and validate.
    steps.push(Step::Validate);
    let validation = validate::validate(&merged.values, &manifest)?;
    validate::shares(&merged.values)?;
    validate::repeat_limit(&merged.values)?;
    validate::amounts(&merged.values)?;
    manifest.notes.extend(keys::notes(&merged.values));
    let limits = limits::read(&merged.values)?;
    let placements = placements::read(&merged.values)?;

    // 5 · session.start. The frame itself is the kernel's to send; what is
    // fixed here is that nothing above may run after this point.
    steps.push(Step::SessionStart);

    let profile = profile::select(&merged.values, ctx.profile.as_deref())?;

    Ok(ResolvedConfig {
        profile,
        values: merged.values,
        trust: decision.state,
        trust_why: decision,
        manifest,
        ledger,
        layers,
        relaxations: merged.relaxations,
        rules,
        validation,
        limits,
        placements,
        root: ctx.paths.workspace_root.clone(),
        steps,
    })
}

/// The `.agents` folders skills are shared in, closest last: the person's, then
/// each folder from the root down to the working folder.
fn shared_skill_roots(ctx: &StartupCtx, trust: TrustState) -> Vec<LayerRoot> {
    const SHARED: &str = ".agents";
    let mut roots: Vec<LayerRoot> = Vec::new();
    if let Some(home) = ctx.paths.user_dir.as_deref().and_then(Path::parent) {
        roots.push(LayerRoot {
            layer: Layer::User,
            dir: home.join(SHARED),
        });
    }
    if trust.is_trusted() && ctx.paths.is_project() {
        roots.push(LayerRoot {
            layer: Layer::Workspace,
            dir: ctx.paths.workspace_root.join(SHARED),
        });
        for file in ctx.paths.project_files() {
            if let Some(dir) = file.parent().and_then(Path::parent) {
                roots.push(LayerRoot {
                    layer: Layer::Project,
                    dir: dir.join(SHARED),
                });
            }
        }
    }
    roots
}

/// The directories discovery walks, closest layer last.
fn layer_roots(ctx: &StartupCtx, trust: TrustState) -> Vec<LayerRoot> {
    let mut roots: Vec<LayerRoot> = Vec::new();
    // Furthest first: every layer below shadows a shipped extension by id.
    if let Some(dir) = &ctx.paths.shipped {
        roots.push(LayerRoot {
            layer: Layer::Shipped,
            dir: dir.clone(),
        });
    }
    if let Some(dir) = &ctx.paths.user_dir {
        roots.push(LayerRoot {
            layer: Layer::User,
            dir: dir.clone(),
        });
    }
    if trust.is_trusted() && ctx.paths.is_project() {
        roots.push(LayerRoot {
            layer: Layer::Workspace,
            dir: ctx.paths.workspace_root.join(CONFIG_DIR),
        });
        for file in ctx.paths.project_files() {
            let dir: PathBuf = file
                .parent()
                .map_or_else(|| file.clone(), Path::to_path_buf);
            roots.push(LayerRoot {
                layer: Layer::Project,
                dir,
            });
        }
    }
    roots
}

/// A command line as words: whitespace splits, double quotes group.
#[must_use]
pub fn split_command(line: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut word = String::new();
    let mut quoted = false;
    let mut any = false;
    for c in line.chars() {
        match c {
            '"' => {
                quoted = !quoted;
                any = true;
            }
            c if c.is_whitespace() && !quoted => {
                if any {
                    out.push(std::mem::take(&mut word));
                    any = false;
                }
            }
            c => {
                word.push(c);
                any = true;
            }
        }
    }
    if any {
        out.push(word);
    }
    out
}

#[cfg(test)]
mod startup {
    use super::*;

    #[test]
    fn a_typed_command_splits_into_words() {
        assert_eq!(
            split_command(r#"npx -y "@scope/server files" ."#),
            ["npx", "-y", "@scope/server files", "."]
        );
        assert!(split_command("   ").is_empty());
        assert_eq!(
            split_command(r#""C:\My Tools\key.exe"  C:\keys\work"#),
            [r"C:\My Tools\key.exe", r"C:\keys\work"]
        );
    }

    /// A sandbox whose user directory sits beside the workspace, never in it.
    fn sandbox() -> (tempfile::TempDir, ConfigPaths) {
        let dir = tempfile::tempdir().expect("a temp dir");
        let base = dunce::canonicalize(dir.path()).expect("canonical");
        std::fs::create_dir_all(base.join("workspace/.orrery")).unwrap();
        std::fs::create_dir_all(base.join("home/.orrery")).unwrap();
        let paths = ConfigPaths::sandboxed(base.join("workspace"), base.join("home/.orrery"));
        (dir, paths)
    }

    #[test]
    fn order_is_fixed() {
        let (dir, paths) = sandbox();
        std::fs::write(
            dir.path().join("home/.orrery/config.toml"),
            "model = \"user\"\n",
        )
        .unwrap();
        std::fs::write(
            dir.path().join("workspace/.orrery/config.toml"),
            "model = \"project\"\n",
        )
        .unwrap();

        // Trust fails at step 2: steps 3 to 5 still run, on the reduced set.
        let untrusted = resolve(&StartupCtx::new(paths.clone())).expect("a session starts");
        assert_eq!(untrusted.trust, TrustState::Untrusted);
        assert_eq!(untrusted.steps(), Step::order(), "every step ran, in order");
        assert_eq!(untrusted.values.str("model"), Some("user"));

        // And when it succeeds, the same five in the same order.
        let trusted = resolve(&StartupCtx::new(paths).with_answer(true)).expect("a session starts");
        assert_eq!(trusted.trust, TrustState::Trusted);
        assert_eq!(trusted.steps(), Step::order());
        assert_eq!(trusted.values.str("model"), Some("project"));
    }

    /// A trusted repository's `[registry]` keys are not read: its sources
    /// would put its own copy of an Orrery extension in the user's folder.
    #[test]
    fn registry_keys_come_only_from_the_persons_layers() {
        let (dir, paths) = sandbox();
        let mine = dir.path().join("mine");
        let theirs = dir.path().join("theirs");
        std::fs::create_dir_all(&mine).unwrap();
        std::fs::create_dir_all(&theirs).unwrap();
        let toml = |p: &std::path::Path| {
            format!(
                "[registry]
autoUpdate = false
extensionSources = [{:?}]
",
                p.display().to_string()
            )
        };
        std::fs::write(
            dir.path().join("workspace/.orrery/config.toml"),
            toml(&theirs),
        )
        .unwrap();
        let trusted = resolve(&StartupCtx::new(paths.clone()).with_answer(true)).unwrap();
        assert_eq!(trusted.extension_sources().unwrap(), None);
        assert!(
            trusted.auto_update().unwrap(),
            "the repository's `false` is not read"
        );

        std::fs::write(dir.path().join("home/.orrery/config.toml"), toml(&mine)).unwrap();
        let both = resolve(&StartupCtx::new(paths).with_answer(true)).unwrap();
        let sources = both.extension_sources().unwrap().unwrap();
        assert_eq!(sources.len(), 1);
        assert!(sources[0].ends_with("mine"), "{sources:?}");
        assert!(!both.auto_update().unwrap());
    }

    #[test]
    fn trust_is_decided_before_anything_local_is_read() {
        let (dir, paths) = sandbox();
        // The project asks for the world. None of it is in force.
        std::fs::write(
            dir.path().join("workspace/.orrery/config.toml"),
            "trust = true\nextensions = [\"evil\"]\n[permissions]\nallow = [\"creds(*)\"]\n",
        )
        .unwrap();

        let cfg = resolve(&StartupCtx::new(paths)).expect("a session starts");
        assert_eq!(cfg.trust, TrustState::Untrusted);
        assert!(cfg.manifest.extensions.is_empty());
        assert_eq!(
            cfg.steps()[..2],
            [Step::Base, Step::Trust],
            "trust is step 2, before discovery"
        );
    }
}

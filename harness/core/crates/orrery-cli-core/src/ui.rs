//! Renderer selection. Every client is a contribution; none is privileged,
//! the linked-in ones included.
//!
//! # What this module does not know
//!
//! Which clients exist. It asks a [`ClientCatalog`] — filled by the facade
//! (whatever the build links, and the kernel's json output), by the
//! `[[provides.clients]]` of every installed extension (decision 0037) — and
//! the answer is a [`ClientDef`] this file cannot tell
//! apart from any other.
//!
//! ratatui and Ink are installed packages like any other (plan 36 task 6): a
//! `native` one is linked by the entry its manifest names, a `node` one is
//! started by its runtime. A `[ui.<id>]` table is an error that says so.
//!
//! Which one runs is [`ClientCatalog::resolve`]'s order (decision 0040 §2):
//! `--ui`, then `[ui] default`, then the first of the fitting role, then an
//! error that says what to install.
//!
//! Implementation plan: `harness/docs/plans/36-clients-are-extensions.md`
//! tasks 4 and 5, over `17-cli.md` task 2 and `19-extension-seams.md` task C.

use std::sync::Arc;

use orrery_client_host::{ClientCatalog, ClientDef, DeclaredClient, ResolveError, Role};
use orrery_ext_api::manifest::{ClientRole, ExtensionManifest, RuntimeKind};

/// A client could not be chosen.
#[derive(Debug, thiserror::Error)]
pub enum UiError {
    /// Decision 0040 §2: not installed, or nothing fits.
    #[error(transparent)]
    Resolve(#[from] ResolveError),
}

/// Which client to use, given what was asked for and where stdout goes.
///
/// `--json` names the kernel's own machine output by capability
/// (decision 0040 §3): it never depends on what is installed, and installing a
/// `machine` client does not change what a script's `--json` prints. The tty
/// rule applies to the **interactive** surface — bare `orrery`, and `attach`.
/// `run` is a non-interactive command whose default is its human output
/// regardless of where stdout goes; see [`for_run`].
///
/// A notice about a choice among several is printed here, once, to a person at
/// a terminal, and never to a pipe.
///
/// # Errors
///
/// [`UiError`] when `--ui` or `[ui] default` names a client that is not
/// installed, or when nothing fits.
pub fn resolve(
    explicit: Option<&str>,
    config_default: Option<&str>,
    json: bool,
    tty: bool,
    catalog: &ClientCatalog,
) -> Result<Arc<ClientDef>, UiError> {
    if json {
        return catalog
            .machine_output()
            .ok_or(UiError::Resolve(ResolveError::NoClient {
                role: Role::Machine,
            }));
    }
    let picked = catalog.resolve(explicit, config_default, tty)?;
    if tty && let Some(notice) = &picked.notice {
        eprintln!("orrery: {notice}");
    }
    Ok(picked.def)
}

/// Which client `run` uses, and whether it uses one at all.
///
/// `--json` and a machine-role `--ui` or `[ui] default` give events;
/// everything else gives the final text, which is what `None` means here. A
/// piped `orrery run` still prints text, because a script that pipes it and
/// wanted events says `--json` — guessing from a pipe would mean the same
/// command printed different things under `| tee`. A client that is named and
/// not installed is still an error: a typo must not quietly become the
/// default.
///
/// # Errors
///
/// [`UiError`] as [`resolve`].
pub fn for_run(
    explicit: Option<&str>,
    config_default: Option<&str>,
    json: bool,
    catalog: &ClientCatalog,
) -> Result<Option<Arc<ClientDef>>, UiError> {
    if json {
        return catalog.machine_output().map(Some).ok_or(UiError::Resolve(
            ResolveError::NoClient {
                role: Role::Machine,
            },
        ));
    }
    if explicit.is_none() && config_default.is_none() {
        return Ok(None);
    }
    let def = catalog.resolve(explicit, config_default, false)?.def;
    Ok((def.role == Role::Machine).then_some(def))
}

/// Whether stdout is a terminal.
#[must_use]
pub fn stdout_is_tty() -> bool {
    std::io::IsTerminal::is_terminal(&std::io::stdout())
}

/// Whether stdin is a terminal: a drawing client reads keys from it.
#[must_use]
pub fn stdin_is_tty() -> bool {
    std::io::IsTerminal::is_terminal(&std::io::stdin())
}

/// `[ui] default`: the client to use when `--ui` is not given. The same as
/// writing `--ui <id>` on every command (decision 0003).
#[must_use]
pub fn config_default(resolved: &orrery_config::ResolvedConfig) -> Option<String> {
    resolved
        .values
        .effective()
        .get("ui")
        .and_then(toml::Value::as_table)
        .and_then(|ui| ui.get("default"))
        .and_then(toml::Value::as_str)
        .map(str::to_owned)
}

/// What `[ui] motion` and `[ui] screenReader` tell a client, as the variables
/// it reads: `ORRERY_REDUCED_MOTION` and `ORRERY_SCREEN_READER`, `1` or `0`.
/// A key not written adds nothing, so the shell's own variable still applies.
///
/// # Errors
///
/// A `ui.motion` other than `full` or `reduced`, or a `ui.screenReader` that
/// is not a boolean, with the fix.
pub fn client_env(
    resolved: &orrery_config::ResolvedConfig,
) -> Result<Vec<(&'static str, String)>, String> {
    env_from(
        resolved
            .values
            .effective()
            .get("ui")
            .and_then(toml::Value::as_table),
    )
}

static CLIENT_ENV: std::sync::OnceLock<Result<Vec<(&'static str, String)>, String>> =
    std::sync::OnceLock::new();

/// [`client_env`] of the config [`catalog`] was built from; nothing before any catalog is.
pub fn kept_client_env() -> Result<&'static [(&'static str, String)], String> {
    match CLIENT_ENV.get() {
        Some(Ok(env)) => Ok(env),
        Some(Err(e)) => Err(e.clone()),
        None => Ok(&[]),
    }
}

fn env_from(ui: Option<&toml::Table>) -> Result<Vec<(&'static str, String)>, String> {
    let mut env = Vec::new();
    let Some(ui) = ui else { return Ok(env) };
    let on = |b: bool| if b { "1" } else { "0" }.to_owned();
    match ui.get("motion") {
        None => {}
        Some(v) => match v.as_str() {
            Some("reduced") => env.push(("ORRERY_REDUCED_MOTION", on(true))),
            Some("full") => env.push(("ORRERY_REDUCED_MOTION", on(false))),
            _ => {
                return Err(format!(
                    "`ui.motion` is `full` or `reduced`, not {v}: write `motion = \"reduced\"` (or `\"full\"`) under [ui] in config.toml"
                ));
            }
        },
    }
    match ui.get("screenReader") {
        None => {}
        Some(toml::Value::Boolean(b)) => env.push(("ORRERY_SCREEN_READER", on(*b))),
        Some(v) => {
            return Err(format!(
                "`ui.screenReader` is `true` or `false`, not {v}: write `screenReader = true` under [ui] in config.toml"
            ));
        }
    }
    Ok(env)
}

/// Every client this build can select: what the facade linked, the clients of
/// every installed extension, and any retired `[ui.<id>]` table.
///
/// A manifest that does not parse contributes nothing here (`orrery ext list`
/// reports it); one broken package is one client missing, not an `orrery` that
/// will not run.
#[must_use]
pub fn catalog(resolved: &orrery_config::ResolvedConfig) -> ClientCatalog {
    // Every route that starts a client builds the catalog first: keep what `[ui]` asks of its process.
    let _ = CLIENT_ENV.set(client_env(resolved));
    let mut catalog = ClientCatalog::new();
    // The facade is the one crate allowed to name a renderer. This file cannot,
    // and after this line it does not know which ones arrived.
    orrery_harness::features::register_clients(&mut catalog);

    let refused = managed_refused_grants(resolved);
    let mut elements = orrery_ext_api::elements::ElementRegistry::default();
    for (file, manifest) in installed_manifests(resolved) {
        // One owner per element id (decision 0039): a second extension
        // providing the same id is said, and its elements are not offered.
        if let Err(why) = elements.add(&manifest) {
            eprintln!("orrery: {why}");
        }
        register_declared_at(&mut catalog, &manifest, &file, &refused);
    }
    catalog.set_known(elements.known());

    // Retired (decision 0037 §6): a table naming a client is an error with the
    // fix, not a client that still works.
    if let Some(id) = retired_tables(resolved).first() {
        crate::exit::fail(crate::exit::Exit::Usage, retired_table(id));
    }
    catalog
}

/// Every element that exists for this configuration: the core set and what
/// installed extensions provide. Unlike [`catalog`] it says nothing about a
/// retired `[ui.<id>]` table: `serve` runs no client, and a stale table is not
/// a reason for it not to start.
#[must_use]
pub fn known_elements(
    resolved: &orrery_config::ResolvedConfig,
) -> std::collections::BTreeSet<String> {
    let mut elements = orrery_ext_api::elements::ElementRegistry::default();
    for (_, manifest) in installed_manifests(resolved) {
        // A clash is the catalog's to report; here the first owner simply wins.
        let _ = elements.add(&manifest);
    }
    elements.known()
}

/// The client grants a **managed** layer refuses every client, whatever its
/// manifest says: `[ui] refuse_grants = ["consent"]` (decision 0041 §2, plan 36
/// task 9). A value from any other layer is not a clamp and is ignored.
#[must_use]
pub fn managed_refused_grants(
    resolved: &orrery_config::ResolvedConfig,
) -> Vec<orrery_ext_api::ClientGrant> {
    resolved
        .values
        .all("ui.refuse_grants")
        .iter()
        .filter(|slot| slot.origin.layer == orrery_proto::Layer::Managed)
        .filter_map(|slot| slot.value.as_array())
        .flatten()
        .filter_map(toml::Value::as_str)
        .filter_map(|g| g.parse().ok())
        .collect()
}

/// A client that may run, with what the host holds it to.
#[derive(Debug)]
pub struct Admitted {
    /// The extension it belongs to.
    pub ext: String,
    /// The element ids its manifest says it draws.
    pub draws: Vec<String>,
    /// The grants it holds: its manifest's less what a managed layer refuses.
    pub grants: Vec<orrery_ext_api::ClientGrant>,
    /// Every element an installed extension provides.
    pub known: std::collections::BTreeSet<String>,
}

impl Admitted {
    /// The channel's terms for this client, registering it on `answerers`.
    #[must_use]
    pub fn opts(
        &self,
        answerers: Arc<orrery_client_host::Answerers>,
    ) -> orrery_client_host::wire::ServeOpts {
        orrery_client_host::wire::ServeOpts::new(self.ext.clone(), self.grants.clone())
            .with_draws(self.draws.clone())
            .with_known(self.known.clone())
            .with_answerers(answerers)
            // A declared client draws: it is given the animation definitions
            // (decision 0043). The kernel's json output never is.
            .with_anims(orrery_client_host::anim::builtin().to_vec())
    }
}

/// Decide whether the chosen client may run: one that does not draw every
/// required element is refused, naming what it lacks and telling its author to
/// implement it (plan 36, scope change of 2026-09-30). `None` for a client the
/// kernel itself provides.
///
/// # Errors
///
/// The refusal, as a sentence with its fix.
pub fn admit(def: &ClientDef, catalog: &ClientCatalog) -> Result<Option<Admitted>, String> {
    let Some(declared) = def.declared() else {
        return Ok(None);
    };
    let assessment = orrery_ext_api::elements::assess(&declared.draws, catalog.known());
    if let Some(why) = assessment.refusal(&def.id) {
        return Err(why);
    }
    let grants: Vec<orrery_ext_api::ClientGrant> = declared
        .grants
        .iter()
        .filter_map(|g| g.parse().ok())
        .collect();
    Ok(Some(Admitted {
        ext: declared.ext.clone(),
        draws: declared.draws.clone(),
        grants,
        known: catalog.known().clone(),
    }))
}

/// `serve`'s answer to an HTTP client that subscribes (plan 36, decision 0041
/// §2): it has no manifest, so what it draws is what it says in `GET /events`.
///
/// - Declares draws: held to the same required-to-run set as any client
///   (refused, naming what it lacks), and put on the consent board as able or
///   not (`consent` drawn, and the grant not refused by a managed layer).
/// - Declares nothing: not on the board, so it can never answer consent; the
///   prompter says so when nothing else can (`session::HubPrompter`).
#[derive(Debug)]
pub struct HttpGate {
    /// Who may answer consent.
    pub answerers: Arc<orrery_client_host::Answerers>,
    /// Grants a managed layer refuses every client.
    pub refused: Vec<orrery_ext_api::ClientGrant>,
    /// Every element that exists.
    pub known: std::collections::BTreeSet<String>,
}

impl orrery_transport::listener::http::AttachGate for HttpGate {
    fn attach(
        &self,
        declared: &orrery_transport::listener::http::Declared,
    ) -> Result<orrery_transport::listener::http::AttachGuard, String> {
        let Some(draws) = &declared.draws else {
            return Ok(Box::new(()));
        };
        let name = declared.client.as_deref().unwrap_or("http");
        let assessment = orrery_ext_api::elements::assess(draws, &self.known);
        if let Some(why) = assessment.refusal(name) {
            return Err(why);
        }
        let verdict = orrery_ext_api::elements::consent_verdict(name, draws, &self.held());
        Ok(Box::new(self.answerers.register(verdict)))
    }

    fn grants(&self, declared: &orrery_transport::listener::http::Declared) -> Vec<String> {
        if declared.draws.is_none() {
            return Vec::new();
        }
        self.held().iter().map(|g| g.as_str().to_owned()).collect()
    }
}

impl HttpGate {
    /// What a declared client holds: `draw`, `consent` and `handoff`, less
    /// what a managed layer refuses every client.
    fn held(&self) -> Vec<orrery_ext_api::ClientGrant> {
        [
            orrery_ext_api::ClientGrant::Draw,
            orrery_ext_api::ClientGrant::Consent,
            orrery_ext_api::ClientGrant::Handoff,
        ]
        .into_iter()
        .filter(|g| !self.refused.contains(g))
        .collect()
    }
}

/// The `[ui.<id>]` tables a configuration still holds, by id.
#[must_use]
pub fn retired_tables(resolved: &orrery_config::ResolvedConfig) -> Vec<String> {
    tables_in(
        resolved
            .values
            .effective()
            .get("ui")
            .and_then(toml::Value::as_table),
    )
}

/// The sub-tables of a `[ui]` table: `default` is a key, `placements` and a
/// Tier 1 element's `show` are chrome config (decision 0087), the rest are clients.
fn tables_in(ui: Option<&toml::Table>) -> Vec<String> {
    ui.into_iter()
        .flatten()
        .filter(|(_, v)| v.is_table())
        .map(|(id, _)| id.clone())
        .filter(|id| id != "placements" && !orrery_proto::TIER1_ELEMENTS.contains(&id.as_str()))
        .collect()
}

/// What a `[ui.<id>]` table says now (decision 0037 §6).
#[must_use]
pub fn retired_table(id: &str) -> String {
    format!(
        "[ui.{id}] is retired — declare the client in an extension \
         ([[provides.clients]]): see extensions/README.md, \"Writing a client\". `orrery install <dir>` installs a package from a directory"
    )
}

/// Add every `[[provides.clients]]` of one manifest. A client id an earlier
/// extension already holds is left to it, and the clash is said.
#[cfg(test)]
pub fn register_declared(catalog: &mut ClientCatalog, manifest: &ExtensionManifest) {
    register_declared_at(catalog, manifest, std::path::Path::new(""), &[]);
}

/// [`register_declared`], with the `orrery.toml` the manifest was read from,
/// which is how the host finds the package's files to start a client.
pub fn register_declared_at(
    catalog: &mut ClientCatalog,
    manifest: &ExtensionManifest,
    file: &std::path::Path,
    refused: &[orrery_ext_api::ClientGrant],
) {
    for client in &manifest.provides.clients {
        if let Some(held) = catalog.get(&client.id) {
            eprintln!(
                "orrery: client \"{}\" of extension `{}` is ignored: \"{}\" is already taken{}",
                client.id,
                manifest.name,
                client.id,
                match held.declared() {
                    Some(d) => format!(" by `{}`", d.ext),
                    None => String::new(),
                }
            );
            continue;
        }
        // A claim that failed its fixture at install is not drawn (decisions
        // 0039 §5, 0040 §5): the record sits in the layer that holds the package.
        let failed = file
            .parent()
            .and_then(std::path::Path::parent)
            .and_then(std::path::Path::parent)
            .map(|layer| orrery_registry::failed_claims(layer, manifest.name.as_str()))
            .unwrap_or_default();
        let declared = DeclaredClient {
            ext: manifest.name.to_string(),
            entry: client.entry.clone(),
            draws: orrery_ext_api::elements::proven_draws(&client.draws, &failed),
            grants: manifest
                .grants
                .client
                .iter()
                .filter(|g| !refused.contains(g))
                .map(|g| g.as_str().to_owned())
                .collect(),
            manifest_file: file.to_path_buf(),
        };
        let role = match client.role {
            ClientRole::Human => Role::Human,
            ClientRole::Machine => Role::Machine,
            ClientRole::Named => Role::Named,
        };
        // A `native` client would be linked into this binary (decision 0038
        // §5), and `orrery` links no renderer (plan 39 P6): every client is a
        // process, ratatui's `process` package (clients/ratatui/package)
        // included. P9 retires `runtime = "native"`.
        if manifest.runtime == RuntimeKind::Native {
            eprintln!(
                "orrery: client \"{}\" of extension `{}` is native and this build links no `{}`; it is ignored",
                client.id, manifest.name, client.entry
            );
            continue;
        }
        catalog.register(ClientDef::from_extension(
            client.id.clone(),
            client.label.clone(),
            role,
            declared,
        ));
    }
}

/// The manifests of every extension the layers in force have installed, in
/// discovery order. The one walk `orrery ext list` also reads.
pub(crate) fn installed_manifests(
    resolved: &orrery_config::ResolvedConfig,
) -> Vec<(std::path::PathBuf, ExtensionManifest)> {
    resolved
        .manifest
        .extensions
        .iter()
        .filter_map(|found| {
            let file = if found.source.is_dir() {
                found.source.join("orrery.toml")
            } else {
                found.source.clone()
            };
            let src = std::fs::read_to_string(&file).ok()?;
            match ExtensionManifest::from_toml_str(&src, file.display().to_string()) {
                Ok(manifest) => Some((file, manifest)),
                Err(e) => {
                    tracing::debug!("{e}");
                    None
                }
            }
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use orrery_client_host::{RenderCtx, RenderError, Renderer, RendererFactory};

    fn env_of(ui: &str) -> Result<Vec<(&'static str, String)>, String> {
        let table: toml::Table = toml::from_str(ui).expect("the fixture parses");
        env_from(Some(&table))
    }

    fn pair(k: &'static str, v: &str) -> (&'static str, String) {
        (k, v.to_owned())
    }

    /// `[ui] motion` and `screenReader` reach a client as its variables; an
    /// absent key adds none, and a wrong value fails with the fix.
    #[test]
    fn ui_keys_become_the_clients_variables() {
        assert_eq!(env_from(None), Ok(Vec::new()));
        assert_eq!(env_of("default = \"ink\""), Ok(Vec::new()));
        assert_eq!(
            env_of("motion = \"full\""),
            Ok(vec![pair("ORRERY_REDUCED_MOTION", "0")])
        );
        assert_eq!(
            env_of("motion = \"reduced\"\nscreenReader = true"),
            Ok(vec![
                pair("ORRERY_REDUCED_MOTION", "1"),
                pair("ORRERY_SCREEN_READER", "1")
            ])
        );
        assert_eq!(
            env_of("screenReader = false"),
            Ok(vec![pair("ORRERY_SCREEN_READER", "0")])
        );
        let bad = env_of("motion = \"slow\"").unwrap_err();
        assert!(bad.contains("`ui.motion` is `full` or `reduced`"), "{bad}");
    }

    struct Never;

    impl RendererFactory for Never {
        fn open(&self, _ctx: RenderCtx) -> Result<Box<dyn Renderer>, RenderError> {
            Err(RenderError::Renderer("a test factory never opens".into()))
        }
    }

    fn manifest(name: &str, clients: &str) -> ExtensionManifest {
        ExtensionManifest::from_toml_str(
            &format!(
                "[extension]\napi = \"orrery-ext/1\"\nname = \"{name}\"\nversion = \"0.1.0\"\n\
                 runtime = \"node\"\n{clients}\n[grants]\nclient = [\"draw\", \"tty\"]\n"
            ),
            format!("{name}/orrery.toml"),
        )
        .expect("the fixture parses")
    }

    fn client(id: &str, role: &str) -> String {
        format!("[[provides.clients]]\nid = \"{id}\"\nrole = \"{role}\"\nentry = \"main.js\"\n")
    }

    /// A catalog shaped like a real build: the kernel's json output, an
    /// installed drawing client and a client only `--ui` reaches.
    fn built() -> ClientCatalog {
        let mut catalog = ClientCatalog::new();
        catalog.register(
            ClientDef::in_process("json", "a stream", Role::Machine, Arc::new(Never)).builtin(),
        );
        register_declared(
            &mut catalog,
            &manifest("drawing-pkg", &client("drawing", "human")),
        );
        register_declared(
            &mut catalog,
            &manifest("acme-pkg", &client("acme", "named")),
        );
        catalog
    }

    /// A package's clients reach the catalog with the grants its manifest
    /// holds, so a client is selectable by the id the manifest gave it.
    #[test]
    fn an_installed_package_feeds_the_catalog() {
        let catalog = built();
        let acme = catalog.get("acme").expect("declared by acme-pkg");
        let declared = acme.declared().expect("a declared client");
        assert_eq!(declared.ext, "acme-pkg");
        assert_eq!(declared.entry, "main.js");
        assert_eq!(declared.grants, ["draw", "tty"]);
        assert_eq!(acme.role, Role::Named);
    }

    /// Piping the output selects the machine output, and a terminal the
    /// drawing client — by role, never by name.
    #[test]
    fn defaults_by_role() {
        let catalog = built();
        assert_eq!(
            resolve(None, None, false, false, &catalog)
                .expect("a default")
                .id,
            "json"
        );
        assert_eq!(
            resolve(None, None, false, true, &catalog)
                .expect("a default")
                .id,
            "drawing"
        );
    }

    /// `--json` is the kernel's output whatever else is installed, `--ui` beats
    /// `[ui] default` beats the role, and the config key alone does what the
    /// flag does (decision 0003).
    #[test]
    fn the_flag_then_the_config_default_then_the_role() {
        let mut catalog = built();
        register_declared(
            &mut catalog,
            &manifest("aaa-pkg", &client("aaa-lines", "machine")),
        );
        assert_eq!(
            resolve(None, None, true, false, &catalog).unwrap().id,
            "json"
        );
        assert_eq!(
            resolve(None, None, false, false, &catalog).unwrap().id,
            "aaa-lines"
        );

        assert_eq!(
            resolve(Some("acme"), Some("drawing"), false, true, &catalog)
                .unwrap()
                .id,
            "acme"
        );
        let by_flag = resolve(Some("acme"), None, false, true, &catalog)
            .unwrap()
            .id
            .clone();
        let by_file = resolve(None, Some("acme"), false, true, &catalog)
            .unwrap()
            .id
            .clone();
        assert_eq!(by_flag, by_file, "the file alone reproduces --ui");
    }

    /// `run` prints text unless it is asked for events, by `--json`, or by a
    /// machine client named on the flag or in the file.
    #[test]
    fn run_is_text_unless_asked() {
        let mut catalog = built();
        register_declared(
            &mut catalog,
            &manifest("aaa-pkg", &client("aaa-lines", "machine")),
        );
        assert!(
            for_run(None, None, false, &catalog)
                .expect("nothing named")
                .is_none()
        );
        assert_eq!(
            for_run(None, None, true, &catalog)
                .unwrap()
                .expect("events")
                .id,
            "json"
        );
        assert!(
            for_run(Some("drawing"), None, false, &catalog)
                .unwrap()
                .is_none(),
            "`run` still prints text when a drawing client was asked for"
        );
        assert_eq!(
            for_run(None, Some("aaa-lines"), false, &catalog)
                .unwrap()
                .expect("a machine default")
                .id,
            "aaa-lines"
        );
        assert!(
            for_run(Some("nope"), None, false, &catalog).is_err(),
            "a typo is not the default"
        );
    }

    /// A client that is named and not installed says how to install it, in the
    /// words of decision 0040, naming what is installed.
    #[test]
    fn a_missing_client_names_the_fix() {
        let catalog = built();
        let err = resolve(Some("ink"), None, false, true, &catalog).expect_err("not installed");
        let text = err.to_string();
        assert!(
            text.starts_with("client \"ink\" is not installed — orrery install <source>"),
            "{text}"
        );
        assert!(text.contains("acme, drawing, json"), "{text}");
        let err = resolve(None, Some("ink"), false, true, &catalog).expect_err("not installed");
        assert!(err.to_string().contains("[ui] default"), "{err}");
    }

    /// With no client at a terminal the message says what to install; the
    /// machine output is still there for a pipe.
    #[test]
    fn no_human_client_at_a_terminal_says_so() {
        let mut catalog = ClientCatalog::new();
        catalog.register(
            ClientDef::in_process("json", "a stream", Role::Machine, Arc::new(Never)).builtin(),
        );
        let err = resolve(None, None, false, true, &catalog).expect_err("nothing draws");
        assert_eq!(
            err.to_string(),
            "no client installed — `orrery install ratatui` installs the terminal client; or use --ui json or run -p"
        );
        assert_eq!(
            resolve(None, None, false, false, &catalog).unwrap().id,
            "json"
        );
        assert!(resolve(None, None, true, true, &ClientCatalog::new()).is_err());
    }

    /// An id two packages both declare goes to the first, and the loser is
    /// not silently swapped in.
    #[test]
    fn a_taken_client_id_stays_with_its_first_package() {
        let mut catalog = built();
        register_declared(
            &mut catalog,
            &manifest("other-pkg", &client("acme", "human")),
        );
        let acme = catalog.get("acme").unwrap();
        assert_eq!(acme.declared().unwrap().ext, "acme-pkg");
        assert_eq!(acme.role, Role::Named);
    }

    /// Plan 39 P6: `orrery` links no renderer, so a `native` package's client
    /// is no client here; a package with any other runtime is one, spawned.
    #[test]
    fn a_native_package_is_not_linked() {
        let native = |name: &str| {
            ExtensionManifest::from_toml_str(
                &format!(
                    "[extension]
api = \"orrery-ext/1\"
name = \"{name}\"
version = \"0.1.0\"
                     runtime = \"native\"
[[provides.clients]]
id = \"{name}\"
role = \"human\"
                     entry = \"bin/{name}\"
[grants]
client = [\"draw\", \"tty\"]
"
                ),
                format!("{name}/orrery.toml"),
            )
            .expect("parses")
        };
        let mut catalog = ClientCatalog::new();
        register_declared(&mut catalog, &native("ghost"));
        register_declared(
            &mut catalog,
            &manifest("ratatui", &client("ratatui", "human")),
        );
        assert!(
            catalog.get("ghost").is_none(),
            "nothing links a native client"
        );
        let def = catalog.get("ratatui").expect("a process client");
        assert!(
            def.factory().is_none(),
            "spawned, not drawn in this process"
        );
        assert_eq!(def.declared().expect("its package's").ext, "ratatui");
        assert_eq!(catalog.resolve(None, None, true).unwrap().def.id, "ratatui");
    }

    /// Only sub-tables of `[ui]` are client tables; `default` is a key.
    #[test]
    fn only_sub_tables_of_ui_are_retired_client_tables() {
        let ui: toml::Table = "default = \"ink\"
[ink]
command = \"node\"
"
        .parse()
        .unwrap();
        assert_eq!(tables_in(Some(&ui)), ["ink"]);
        let only_default: toml::Table = "default = \"ink\"
"
        .parse()
        .unwrap();
        assert!(tables_in(Some(&only_default)).is_empty());
        assert!(tables_in(None).is_empty());
    }

    /// A `[ui.<id>]` table is retired and the message says where to declare
    /// the client instead.
    #[test]
    fn a_ui_table_points_at_the_extension_manifest() {
        let text = retired_table("acme");
        assert!(text.contains("[ui.acme] is retired"), "{text}");
        assert!(text.contains("[[provides.clients]]"), "{text}");
        assert!(text.contains("extensions/README.md"), "{text}");
    }
    /// Plan 36 task 7: a chosen client is admitted, or refused naming what it
    /// lacks; the kernel's own output is never assessed.
    #[test]
    fn admit_refuses_a_client_that_cannot_run() {
        let mut catalog = built();
        let refused = admit(&catalog.get("acme").unwrap(), &catalog).expect_err("no `draws`");
        assert!(
            refused.contains("thread") && refused.contains("implement"),
            "{refused}"
        );
        assert!(
            admit(&catalog.get("json").unwrap(), &catalog)
                .unwrap()
                .is_none()
        );

        let all: Vec<String> = orrery_ext_api::elements::REQUIRED_TO_RUN
            .iter()
            .map(|d| format!("\"{d}\""))
            .collect();
        let with_draws = format!(
            "{}draws = [{}]
",
            client("full", "named"),
            all.join(", ")
        );
        register_declared(&mut catalog, &manifest("full-pkg", &with_draws));
        let admitted = admit(&catalog.get("full").unwrap(), &catalog)
            .expect("admitted")
            .expect("declared");
        assert_eq!(admitted.ext, "full-pkg");
        assert_eq!(admitted.grants.len(), 2, "draw and tty");
    }

    /// Plan 36 gap 2: a claim that failed its fixture at install is remembered
    /// in the layer and is not held at attach.
    #[test]
    fn a_claim_that_failed_its_fixture_at_install_is_not_held() {
        let layer = tempfile::tempdir().unwrap();
        let ext_dir = layer.path().join("extensions/acme-pkg");
        std::fs::create_dir_all(&ext_dir).unwrap();
        std::fs::create_dir_all(layer.path().join("registry/conformance")).unwrap();
        std::fs::write(
            layer.path().join("registry/conformance/acme-pkg.json"),
            r#"{"markdown":"case `base`: no blocks"}"#,
        )
        .unwrap();
        let manifest = manifest(
            "acme-pkg",
            &format!(
                "{}draws = [\"thread\", \"markdown\"]
",
                client("acme", "named")
            ),
        );
        let mut catalog = ClientCatalog::new();
        register_declared_at(&mut catalog, &manifest, &ext_dir.join("orrery.toml"), &[]);
        let def = catalog.get("acme").unwrap();
        assert_eq!(def.declared().unwrap().draws, vec!["thread".to_owned()]);
    }

    /// Plan 36 task 9: only a managed layer's `[ui] refuse_grants` removes a
    /// grant; the same key in the user layer is not a clamp.
    #[test]
    fn a_refused_grant_is_left_out_of_what_the_client_holds() {
        let mut catalog = ClientCatalog::new();
        let m = manifest("acme-pkg", &client("acme", "named"));
        register_declared_at(
            &mut catalog,
            &m,
            std::path::Path::new(""),
            &[orrery_ext_api::ClientGrant::Tty],
        );
        let def = catalog.get("acme").unwrap();
        let held = &def.declared().unwrap().grants;
        assert_eq!(held, &vec!["draw".to_owned()]);
    }
}

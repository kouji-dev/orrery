//! One module per subcommand, as `17-cli.md` lays them out. Each lands with
//! its own plan; until then it exits 2 naming that plan.

pub mod acp;
pub mod acp_commands;
pub mod acp_install;
pub mod ade_import;
pub mod attach;
pub mod client;
pub mod cluster;
pub mod cmux_import;
pub mod command;
pub mod config;
pub mod context;
pub mod eval;
pub mod ext;
pub mod first_run;
pub mod import;
pub mod init;
pub mod install;
pub mod interactive;
pub mod layers;
pub mod ledger;
pub mod machine;
pub mod mcp;
pub mod models;
pub mod permissions;
pub mod profile;
pub mod providers;
pub mod registry;
pub mod replay;
pub mod run;
pub mod serve;
pub mod session;
pub mod skills;
pub mod trust;
pub mod ui;
pub mod workflow;

use std::path::PathBuf;

use orrery_harness::ProviderChoice;
use orrery_kernel::KernelConfig;

use crate::args::Cli;
use crate::exit::{Exit, fail};
use crate::session::Setup;

/// A cloud command in a build without the `cloud` feature (harness decision
/// 0059 §3): it says so and exits non-zero, never silently.
#[cfg(not(feature = "cloud"))]
pub fn no_cloud(command: &str) -> ! {
    crate::exit::fail_with(
        Exit::Usage,
        &crate::style::Report::failure(format!(
            "`{command}`: this build has no `cloud` feature; install the release build"
        ))
        .step(
            "or build it with the feature",
            "cargo build -p orrery-cli --features cloud",
        ),
    )
}

/// What this machine is called before it is joined to an account.
pub fn host_name() -> String {
    ["COMPUTERNAME", "HOSTNAME"]
        .iter()
        .find_map(|v| std::env::var(v).ok().filter(|h| !h.trim().is_empty()))
        .unwrap_or_else(|| "this machine".to_owned())
}

/// The forms `--provider` understands, **generated from what is registered**.
///
/// It used to be a `const &str` listing five forms by hand, beside a `match`
/// listing six kinds by hand, beside a third copy of the same table in
/// `orrery-harness::config`. The copies drifted exactly as the comment in
/// `build.rs` predicted they would: the help never learned `gemini`, so the
/// `--provider` message lied about what the build could do.
///
/// Now there is one source — the provider defs this build registered — and the
/// help cannot disagree with the binary, because it is made out of it.
fn forms() -> String {
    orrery_harness::features::providers()
        .into_iter()
        .map(|def| {
            let form = format!("{}:{}", def.id, def.form);
            format!("  {form:<34} {}", def.label)
        })
        .collect::<Vec<_>>()
        .join("\n")
}

/// The one provider id this module reads rather than forwards.
///
/// Not a vendor and not a special case in the registry: it is the one form that
/// repeats, because a fixture is a stream per pass and every other kind is a
/// single endpoint. See `ProviderChoice::Fixture`.
const FIXTURE: &str = "fixture";

/// Turn the `--provider` flags into the choice they name.
///
/// `None` when none was given: the caller falls back to a `[provider]` table,
/// which is the other route to this same enum. The two reach the same set of
/// providers by construction now — both ask the registry — where before they
/// were two hand-kept tables that had already come apart.
fn provider_choice(cli: &Cli, resolved: &orrery_config::ResolvedConfig) -> Option<ProviderChoice> {
    if cli.provider.is_empty() {
        return None;
    }
    // `fixture:` is the one repeatable form: one stream per pass, the last
    // repeating. Every other kind describes a single endpoint, so a second one
    // is an ambiguity rather than a second pass.
    let fixtures: Vec<PathBuf> = cli
        .provider
        .iter()
        .filter_map(|spec| spec.strip_prefix("fixture:"))
        .filter(|path| !path.is_empty())
        .map(PathBuf::from)
        .collect();
    if fixtures.len() == cli.provider.len() {
        return Some(ProviderChoice::Fixture { passes: fixtures });
    }
    if cli.provider.len() > 1 {
        fail(
            Exit::Usage,
            format!(
                "`--provider` was given {n} times with more than one kind; \
                 only `fixture:` repeats, one stream per pass",
                n = cli.provider.len()
            ),
        );
    }
    let spec = &cli.provider[0];
    let (kind, rest) = spec.split_once(':').unwrap_or((spec.as_str(), ""));
    // `<model>@<base-url>` — split on the first `@`, because a model id never
    // has one and a URL after it may have anything.
    let (model, base_url) = match rest.split_once('@') {
        Some((model, url)) => (model, Some(url)),
        None => (rest, None),
    };
    if kind == FIXTURE {
        fail(
            Exit::Usage,
            "`fixture:` needs a path: `fixture:<path-to.jsonl>`",
        );
    }
    // A setup's name is as good as a provider's (decision 0003): its table
    // — `kind`, `apiKey`, `baseUrl` — is the base, and what the flag says after
    // the colon goes over it.
    let configured = orrery_harness::configured_providers(&resolved.values, &resolved.profile.name)
        .into_iter()
        .find(|(name, _)| name == kind)
        .map(|(_, settings)| settings);
    if configured.is_none() {
        load_providers(cli, resolved);
    }
    if configured.is_none() && orrery_harness::features::provider(kind).is_none() {
        fail(
            Exit::Usage,
            format!(
                "`{kind}` is not a provider. What this build has:\n{}",
                forms()
            ),
        );
    }
    // Everything after the id is the provider's, unread. No default model, no
    // well-known port, no grant name: each of those was core knowing something
    // about somebody else's endpoint, and each now lives in the crate that
    // dials it.
    let mut settings = configured.unwrap_or_default();
    if !model.is_empty() {
        settings = settings.with("model", model);
    }
    if let Some(base_url) = base_url {
        settings = settings.with("base_url", base_url);
    }
    Some(ProviderChoice::Named {
        id: kind.to_owned(),
        settings,
    })
}

/// The model a [`ProviderChoice`] was named with, if it was named with one.
///
/// `model` is the one key [`ProviderSettings`](orrery_ext_api::def::ProviderSettings) gives an accessor for, and this
/// is why: the kernel has to put *something* in the request, and the only
/// honest something is what the person wrote after the colon. Core still learns
/// nothing about what the id means — it reads a model id and hands it back.
fn model_named_by(choice: Option<&ProviderChoice>) -> Option<String> {
    match choice? {
        ProviderChoice::Named { settings, .. } => settings.model().map(str::to_owned),
        // A fixture replays a file whatever it is asked for, and `Custom` is an
        // embedder that never went through a flag.
        _ => None,
    }
}

/// The provider in use and the model it will be asked for, as the layers say.
///
/// The same precedence [`setup`] runs on, minus the flag: `[provider]` or
/// `[providers].default` picks the provider, and a top-level `model =` beats
/// the provider table's own `model`. What `orrery models` marks "in use" and
/// what a turn runs on have to be the one answer.
pub fn active_choice(
    values: &orrery_config::provenance::Provenanced,
    profile: &str,
) -> Option<(String, Option<String>)> {
    let ProviderChoice::Named { id, settings } =
        orrery_harness::config::provider_choice(values, profile)?
    else {
        return None;
    };
    let top = [format!("profile.{profile}.model"), "model".to_owned()]
        .into_iter()
        .find_map(|k| values.str(&k).map(str::to_owned));
    let model = top.or_else(|| settings.model().map(str::to_owned));
    Some((id, model))
}

/// The provider the layers name and the kernel they build, with the
/// `--max-turns` / `--budget` flags put back over them: what [`setup`] does
/// when no `--provider` flag speaks. A node reads it again for each new
/// session, so a provider the cloud delivered after it started is the one
/// that session runs on (decision 0052).
pub fn layered_provider(
    resolved: &orrery_config::ResolvedConfig,
    (max_turns, budget): (Option<u32>, Option<u64>),
) -> (Option<ProviderChoice>, KernelConfig) {
    let provider =
        orrery_harness::config::provider_choice(&resolved.values, &resolved.profile.name);
    let mut kernel = orrery_harness::kernel_config(
        &resolved.values,
        &resolved.profile.name,
        KernelConfig {
            model: model_named_by(provider.as_ref()).unwrap_or_else(|| "fixture".to_owned()),
            system_prompt: orrery_harness::top::DEFAULT_BASE_PROMPT.to_owned(),
            ..KernelConfig::default()
        },
    );
    if let Some(turns) = max_turns {
        kernel.budget.max_turns = turns;
    }
    if let Some(micro) = budget {
        kernel.budget.max_micro_usd = Some(micro);
    }
    (provider, kernel)
}

/// `--reasoning <level>` over the provider's own `reasoning` key, for this run
/// only (decision 0049 names the key; decision 0003: a flag beats a file and
/// writes nothing). A fixture replays a file and has no such key.
fn with_reasoning(provider: Option<ProviderChoice>, level: Option<&str>) -> Option<ProviderChoice> {
    match (provider, level) {
        (Some(ProviderChoice::Named { id, settings }), Some(level)) => {
            Some(ProviderChoice::Named {
                id,
                settings: settings.with(orrery_ext_api::def::REASONING, level),
            })
        }
        (provider, _) => provider,
    }
}

/// Turn the global flags into something [`Session::build`] can use.
///
/// [`Session::build`]: crate::session::Session::build
pub fn setup(cli: &Cli) -> Setup {
    setup_from(cli, &layers::resolve_quietly(cli, cli.profile.as_deref()))
}

/// [`setup`], from layers the caller already resolved (bare `orrery` and `run`
/// resolve once, in the first run, and hand it down).
pub fn setup_from(cli: &Cli, resolved: &orrery_config::ResolvedConfig) -> Setup {
    layers::narrate(cli, resolved);
    let workspace = cli.workspace.clone().unwrap_or_else(|| {
        std::env::current_dir().unwrap_or_else(|e| fail(Exit::Usage, format!("no workspace: {e}")))
    });
    let state_dir = cli
        .state_dir
        .clone()
        .unwrap_or_else(|| workspace.join(".orrery"));
    // The layers on disk, folded into the shape the kernel runs on. This is the
    // one path from a config file to a running turn: without it `maxUsd` is
    // inert, the retry policy is whatever was compiled in, and `--profile` picks
    // a name nothing reads. Resolving exits 2 on a file that will not parse,
    // which is the right answer for something a person wrote.
    // The flag first, then the `[provider]` table in force. Neither is
    // privileged over the other in what it can *name*; the flag simply wins
    // when both speak.
    let flagged = provider_choice(cli, resolved);
    let from_flag = model_named_by(flagged.as_ref());
    let provider = flagged.or_else(|| {
        orrery_harness::config::provider_choice(&resolved.values, &resolved.profile.name)
    });
    let provider = with_reasoning(provider, cli.reasoning.as_deref());
    // **The model a provider was named with is the model the turn asks for.**
    //
    // It was not, and the defect was invisible for as long as the only reachable
    // provider was the fixture, which ignores the model and replays a file
    // whatever you ask it. Point the same flag at a real endpoint and the
    // request goes out asking for `fixture`, which every server on earth answers
    // `no_such_model` to — `orrery --provider ollama:qwen3:4b run -p hi` failed
    // exactly that way.
    //
    // Three sources, closest first: the `--provider <id>:<model>` flag, the
    // top-level `model =` key, then `[provider] model`. The flag is applied
    // after the layers because a flag beats a file, which is the same precedence
    // the provider *choice* above already follows.
    let kernel = orrery_harness::kernel_config(
        &resolved.values,
        &resolved.profile.name,
        KernelConfig {
            model: model_named_by(provider.as_ref()).unwrap_or_else(|| "fixture".to_owned()),
            system_prompt: orrery_harness::top::DEFAULT_BASE_PROMPT.to_owned(),
            ..KernelConfig::default()
        },
    );
    let mut kernel = match from_flag {
        Some(model) => KernelConfig { model, ..kernel },
        None => kernel,
    };
    // A flag beats a file, and writes nothing (decision 0116 §4).
    if let Some(prompt) = &cli.system_prompt {
        kernel.system_prompt.clone_from(prompt);
    }
    // The main agent's budget: a flag beats `[budget]` (decision 0029 §1).
    if let Some(turns) = cli.max_turns {
        kernel.budget.max_turns = turns;
    }
    if let Some(micro) = cli.budget {
        kernel.budget.max_micro_usd = Some(micro);
    }

    let cwd = cli.cwd.clone().unwrap_or_else(|| workspace.clone());
    let mut top = orrery_harness::config::top_settings(resolved, &cwd);
    if let Some(append) = &cli.append_system_prompt {
        top.append = Some(append.clone());
    }

    let mut setup = Setup {
        workspace,
        top,
        state_dir,
        provider,
        kernel,
        // Set by `apply_layers` below.
        consent: orrery_policy::ConsentMode::Ask,
        skills_index_share: 0.0,
        tools_defer_at: 0.0,
        deferred_groups: Vec::new(),
        declared_groups: Vec::new(),
        named: orrery_harness::NamedParts::default(),
        profile: String::new(),
        routing_toml: None,
        extensions: Vec::new(),
        placements: orrery_config::Placements::default(),
        mcp_servers: Vec::new(),
        skills: Vec::new(),
        tree: orrery_agents::AgentLimits::default(),
        timing: orrery_agents::Timing::default(),
        extension_params: std::collections::BTreeMap::new(),
        driver: None,
        router: None,
        // Same argument, for `[permissions]`: what `permissions explain` says
        // and what a turn is allowed to do have to be the one rule set, or a
        // denial the operator was shown is a denial nothing enforces.
        policy: std::sync::Arc::new(layers::rules(cli, resolved)),
        session: if cli.continue_session {
            orrery_harness::resume::SessionChoice::Continue
        } else if let Some(id) = &cli.resume {
            orrery_harness::resume::SessionChoice::Resume(id.clone())
        } else {
            orrery_harness::resume::SessionChoice::New
        },
        endpoint: None,
        child_env: orrery_broker::ChildEnv::default(),
        holder: match &cli.command {
            None => "interactive".to_owned(),
            Some(crate::args::Command::Serve { .. }) => "serve".to_owned(),
            Some(crate::args::Command::Acp) => "acp".to_owned(),
            Some(crate::args::Command::Node { .. }) => "node".to_owned(),
            Some(_) => "run".to_owned(),
        },
    };
    apply_layers(&mut setup, resolved);
    // `--consent` beats the profile's, and `run` has nobody to ask: it denies
    // where a person at a terminal is asked.
    let named = Some(resolved.profile.name.as_str()).filter(|n| !n.is_empty());
    if let Some(flag) = cli.consent {
        setup.consent = orrery_config::profile::clamp_consent(&resolved.values, named, flag.into());
    } else if matches!(cli.command, Some(crate::args::Command::Run { .. })) {
        setup.consent = orrery_config::profile::consent_of(&resolved.values, named)
            .unwrap_or(orrery_policy::ConsentMode::Never);
    }
    setup
}

/// Everything the layers alone decide about a session in `resolved.root`,
/// replacing whatever `setup` held: what [`setup_from`] and a node's session
/// in a folder share. Never exits, asks or prints. The provider, the kernel,
/// the rules and the top are the caller's: flags and failures reach those.
pub fn apply_layers(setup: &mut Setup, resolved: &orrery_config::ResolvedConfig) {
    let (values, profile) = (&resolved.values, resolved.profile.name.as_str());
    let named = Some(profile).filter(|n| !n.is_empty());
    setup.consent = orrery_config::profile::consent_of(values, named)
        .unwrap_or(orrery_policy::ConsentMode::Ask);
    setup.skills_index_share = orrery_harness::config::skills_index_share(values, profile);
    setup.tools_defer_at = orrery_harness::config::tools_defer_at(values, profile);
    (setup.deferred_groups, setup.declared_groups) =
        orrery_harness::config::deferred_extensions(values);
    setup.named = orrery_harness::NamedParts::of(resolved);
    // `--profile`, else `[profiles] default`, else `default` (decision 0061).
    setup.profile = profile.to_owned();
    // The `[[route]]` list lives beside `[permissions]`, in the workspace's own
    // `orrery.toml`. One file a person already has, rather than a flag: a
    // routing rule and a permission rule are the same kind of thing and belong
    // in the same place. An untrusted workspace's is not read.
    setup.routing_toml = resolved
        .loads_workspace_layer()
        .then(|| std::fs::read_to_string(resolved.root.join("orrery.toml")).ok())
        .flatten();
    // What `orrery ext list` prints and what a turn can actually call have
    // to be the same set, or installing an extension is theatre.
    setup.extensions = orrery_harness::extension_sources(resolved);
    setup.placements = resolved.placements.clone();
    // Same argument again, for plan 13: `orrery mcp tools <server>` did a
    // real handshake and listed real tools, and a turn calling one of them
    // got `no-such-tool` - because `orrery-cli` depended on `orrery-mcp`
    // and `orrery-harness` did not, so the run path never saw a server.
    // One list, read here, used by both.
    setup.mcp_servers = mcp::declared_in(resolved);
    // And for the other half of plan 13: every skill found, since each
    // agent's index holds what its own `scope` lets it load (decision 0117
    // §3), which is the same answer `orrery skills list --agent` gives.
    setup.skills = skills::discover_in(resolved).skills.all().to_vec();
    setup.tree = orrery_harness::tree_limits(values, profile);
    setup.timing = orrery_harness::agent_timing(values, profile);
    // Personas discovery found go to the extension that reads them
    // (decision 0013).
    setup.extension_params = orrery_harness::with_agent_files(
        orrery_harness::extension_params(values),
        &resolved.manifest,
        &resolved.root,
    );
    setup.driver = values.str("driver").map(str::to_owned);
    setup.router = values.str("router").map(str::to_owned);
}

/// Read the providers the installed and shipped extensions serve, once, so a
/// command that lists or checks one before a session is open sees them (plan
/// 39 P7, P9): from their manifests and the offers cache, each started once
/// only when the cache misses. A session serves its own.
pub(crate) fn load_providers(cli: &Cli, resolved: &orrery_config::ResolvedConfig) {
    let workspace = cli
        .workspace
        .clone()
        .unwrap_or_else(|| std::env::current_dir().unwrap_or_default());
    let mut config = orrery_harness::ResolvedConfig::fixture(&workspace, Vec::new());
    config.state_dir = session::state_dir(cli);
    config.policy = Some(std::sync::Arc::new(layers::rules(cli, resolved)));
    let installed = orrery_harness::Installed::of(resolved);
    config.extensions = installed.sources;
    config.extension_params = installed.params;
    config.placements = installed.placements;
    orrery_harness::features::load_served(&config);
}

/// The provider ids the installed and shipped extensions declare, from their
/// manifests alone (`--version --json`): nothing is started, nothing asked.
pub fn declared_providers() -> Vec<String> {
    let cli = <Cli as clap::Parser>::parse_from(["orrery"]);
    orrery_harness::features::declared_providers(&orrery_harness::extension_sources(
        &layers::resolve_answering(&cli, None, None),
    ))
}

/// Build a session for the interactive client, which opens with nothing set up.
///
/// Where [`session`] refuses "no model named", this builds anyway with an
/// empty provider slot: the client is where a person sets one up, so refusing
/// to open it is refusing the one place the fix is.
pub fn open_session(cli: &Cli) -> crate::session::Session {
    open_session_from(&setup(cli))
}

/// [`open_session`], from a setup already read.
pub fn open_session_from(setup: &Setup) -> crate::session::Session {
    match crate::session::Session::open(setup) {
        Ok(session) => session,
        Err(e) => fail(Exit::Kernel, e),
    }
}

/// Build a session, or exit with the code the failure deserves.
pub fn session(cli: &Cli) -> crate::session::Session {
    session_from(&setup(cli))
}

/// [`session`], from a setup already read.
pub fn session_from(setup: &Setup) -> crate::session::Session {
    built(crate::session::Session::build(setup))
}

/// [`session_from`] for `orrery run -p`: no client can join it later, so it keeps no replay ring.
pub fn run_session_from(setup: &Setup) -> crate::session::Session {
    built(crate::session::Session::build_unreplayed(setup))
}

fn built(
    session: Result<crate::session::Session, crate::session::SetupError>,
) -> crate::session::Session {
    match session {
        Ok(session) => session,
        // The one failure a person meets before they have got anything
        // working, so it is the one that most needs to be a list rather than a
        // paragraph.
        Err(crate::session::SetupError::NoProvider) => crate::exit::fail_with(
            Exit::Usage,
            &crate::style::Report::failure("no model named")
                .step("see what this build has", "orrery providers")
                .step("then name one", "orrery --provider <id>:<model>")
                .step("or set it once", "a [provider] table in orrery.toml")
                .note("nothing is assumed: a default model would be somebody's money spent without being asked"),
        ),
        Err(e) => fail(Exit::Kernel, e),
    }
}

/// Micro-USD as a person reads it (decision 0019): two decimals, or four
/// under a cent so a real cost never reads `$0.00`.
pub(crate) fn usd(micro: u64) -> String {
    #[allow(clippy::cast_precision_loss)]
    let dollars = micro as f64 / 1_000_000.0;
    if micro > 0 && micro < 10_000 {
        format!("${dollars:.4}")
    } else {
        format!("${dollars:.2}")
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use orrery_ext_api::def::ProviderSettings;

    fn named(model: Option<&str>) -> ProviderChoice {
        let mut settings = ProviderSettings::new();
        if let Some(model) = model {
            settings = settings.with("model", model);
        }
        ProviderChoice::Named {
            id: "vendorco".to_owned(),
            settings,
        }
    }

    /// `--reasoning` goes over the provider's own `reasoning` key, and only
    /// when it was given; a fixture has no key to set.
    #[test]
    fn the_reasoning_flag_beats_the_providers_key() {
        use orrery_ext_api::def::Reasoning;
        let configured = ProviderChoice::Named {
            id: "vendorco".to_owned(),
            settings: ProviderSettings::new().with("reasoning", "low"),
        };
        let level = |choice: Option<ProviderChoice>| match choice {
            Some(ProviderChoice::Named { settings, .. }) => settings.reasoning().unwrap(),
            _ => None,
        };
        assert_eq!(
            level(with_reasoning(Some(configured.clone()), Some("high"))),
            Some(Reasoning::High)
        );
        assert_eq!(
            level(with_reasoning(Some(configured), None)),
            Some(Reasoning::Low),
            "unset leaves the file's"
        );
        assert_eq!(
            level(with_reasoning(Some(named(None)), Some("off"))),
            Some(Reasoning::Off)
        );
        assert!(matches!(
            with_reasoning(
                Some(ProviderChoice::Fixture { passes: vec![] }),
                Some("high")
            ),
            Some(ProviderChoice::Fixture { .. })
        ));
        assert!(with_reasoning(None, Some("high")).is_none());
    }

    /// The model after the colon is the model the request asks for.
    #[test]
    fn a_named_provider_carries_its_model() {
        assert_eq!(
            model_named_by(Some(&named(Some("vendorco-large")))).as_deref(),
            Some("vendorco-large")
        );
    }

    /// And a provider named without one leaves the model to the layers, which
    /// is what keeps a bare `--provider <id>` reading `model =` from a file.
    #[test]
    fn a_provider_named_without_a_model_decides_nothing() {
        assert_eq!(model_named_by(Some(&named(None))), None);
        assert_eq!(model_named_by(None), None);
        assert_eq!(
            model_named_by(Some(&ProviderChoice::Fixture {
                passes: vec![PathBuf::from("a.jsonl")]
            })),
            None,
            "a fixture replays a file whatever it is asked for"
        );
    }

    /// A folder's layers as a node session reads them, with a user folder of
    /// the test's own: nothing of the machine is read.
    fn resolved_in(
        base: &std::path::Path,
        name: &str,
        config: &str,
        trusted: bool,
    ) -> orrery_config::ResolvedConfig {
        let folder = base.join(name);
        std::fs::create_dir_all(folder.join(".orrery")).unwrap();
        std::fs::create_dir_all(base.join("home")).unwrap();
        std::fs::write(folder.join(".orrery/config.toml"), config).unwrap();
        std::fs::write(folder.join("orrery.toml"), format!("# {name}\n")).unwrap();
        let paths = orrery_config::ConfigPaths::sandboxed(&folder, base.join("home"));
        orrery_config::resolve(&orrery_config::StartupCtx::new(paths).with_answer(trusted)).unwrap()
    }

    const NODES: &str = "consent = \"always\"\ndriver = \"nodes-driver\"\nrouter = \"nodes-router\"\n\
        [mcp_servers.nodes]\ncommand = \"nodes-server\"\n\
        [extensions.probe]\ndeferred = true\nfrom = \"node\"\n";
    const FOLDERS: &str = "consent = \"never\"\ndriver = \"folders-driver\"\ncompactor = \"folders-compactor\"\n\
        [mcp_servers.folders]\ncommand = \"folders-server\"\n\
        [tree]\nmaxDepth = 1\n\
        [extensions.probe]\ndeferred = false\nfrom = \"folder\"\nresident = true\n";

    /// The setup of a node whose own workspace says [`NODES`].
    fn nodes_setup(base: &std::path::Path) -> Setup {
        let resolved = resolved_in(base, "node", NODES, true);
        let workspace = base.join("node").display().to_string();
        let cli =
            <Cli as clap::Parser>::parse_from(["orrery", "--workspace", &workspace, "node", "run"]);
        setup_from(&cli, &resolved)
    }

    /// A session on a folder runs on that folder's settings: each is the
    /// folder's, and what only the node's own workspace said is gone.
    #[test]
    fn a_trusted_folders_layers_replace_the_nodes() {
        let base = tempfile::tempdir().unwrap();
        let mut setup = nodes_setup(base.path());
        assert_eq!(setup.driver.as_deref(), Some("nodes-driver"));
        apply_layers(
            &mut setup,
            &resolved_in(base.path(), "folder", FOLDERS, true),
        );
        assert_eq!(setup.consent, orrery_policy::ConsentMode::Never);
        assert_eq!(setup.driver.as_deref(), Some("folders-driver"));
        assert_eq!(setup.router, None, "the node's own stays behind");
        assert_eq!(setup.named.compactor.as_deref(), Some("folders-compactor"));
        assert_eq!(setup.routing_toml.as_deref(), Some("# folder\n"));
        assert_eq!(setup.tree.max_depth, 1);
        assert_eq!(setup.extension_params["probe"]["from"], "folder");
        assert_eq!(setup.placements.resident.get("probe"), Some(&true));
        assert!(
            setup.deferred_groups.is_empty(),
            "{:?}",
            setup.deferred_groups
        );
        assert_eq!(setup.declared_groups, ["probe"]);
        let servers: Vec<_> = setup.mcp_servers.iter().map(|s| s.name.as_str()).collect();
        assert_eq!(servers, ["folders"]);
    }

    /// An untrusted folder's files change nothing, `orrery.toml` included, and
    /// the node's own workspace does not speak for it either.
    #[test]
    fn an_untrusted_folders_layers_are_not_read() {
        let base = tempfile::tempdir().unwrap();
        let mut setup = nodes_setup(base.path());
        apply_layers(
            &mut setup,
            &resolved_in(base.path(), "folder", FOLDERS, false),
        );
        assert_eq!(setup.consent, orrery_policy::ConsentMode::Ask);
        assert_eq!((setup.driver, setup.router), (None, None));
        assert_eq!(setup.named.compactor, None);
        assert_eq!(setup.routing_toml, None);
        assert_eq!(setup.tree, orrery_agents::AgentLimits::default());
        assert!(
            setup.extension_params.is_empty(),
            "{:?}",
            setup.extension_params
        );
        assert!(setup.deferred_groups.is_empty() && setup.declared_groups.is_empty());
        assert!(setup.mcp_servers.is_empty(), "{:?}", setup.mcp_servers);
    }
}

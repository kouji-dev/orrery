//! `orrery mcp` - the MCP servers a workspace declares, and what they offer.
//!
//! # Why this command exists
//!
//! `orrery-mcp` was built and tested and sat outside the binary's dependency
//! closure entirely, which is why section 8 phase 7 read PARTIAL: a person could
//! declare `[mcp_servers.github]` in their config and had no way to ask whether
//! the harness had seen it, whether it starts, or what it would contribute.
//! That is three questions, and they are the three subcommands.
//!
//! # Discovery starts nothing
//!
//! §4.11's lifecycle rule is that a server is **discovered at session start and
//! connected when first needed**, so `mcp list` starts no process: it reports
//! what the single discovery pass found and what configuration declared, and
//! every server reads `discovered`. `mcp tools` is the one that connects, and it
//! says so by connecting only to the server it was asked about.
//!
//! # No network
//!
//! Only `stdio` servers can be started from here. An `http` server is listed and
//! refused with a sentence, because reaching one is a network call and a network
//! call needs a broker, a grant and a session — which is `orrery run`, not an
//! inspection command.
//!
//! Implementation plan: `harness/docs/plans/13-skills-mcp.md`, rendered by
//! `harness/docs/plans/17-cli.md` task 11.

use std::collections::BTreeMap;

use orrery_mcp::{ServerSpec, Servers};
use orrery_proto::Layer;

use crate::args::{Cli, McpCommand};
use crate::cmd::layers;
use crate::exit::{Exit, fail, fail_with};
use crate::style;

/// Dispatch an `mcp` subcommand.
pub fn dispatch(cli: &Cli, command: &McpCommand) -> ! {
    match command {
        McpCommand::List => list(cli),
        McpCommand::Tools { server } => tools(cli, server),
        McpCommand::Login { server } => login(cli, server),
    }
}

/// Sign in to one `oauth = true` server (decision 0084 §3). The token is
/// runtime state the host keeps, beside a provider's; the next session that
/// reaches the server sends it, and renews it when it runs out.
fn login(cli: &Cli, server: &str) -> ! {
    let resolved = layers::resolve(cli);
    let specs = declared_in(&resolved);
    let Some(spec) = specs.iter().find(|s| s.name == server) else {
        fail_with(
            Exit::Usage,
            &style::Report::failure(format!("no MCP server `{server}` is declared"))
                .step("see what is", "orrery mcp list"),
        );
    };
    if !spec.oauth {
        fail_with(
            Exit::Usage,
            &style::Report::failure(format!("`{server}` does not sign in with OAuth")).step(
                "turn it on",
                format!("oauth = true under [mcp_servers.{server}]"),
            ),
        );
    }
    let mut config = orrery_harness::ResolvedConfig::from_layers(
        &resolved,
        orrery_harness::ProviderChoice::Fixture { passes: Vec::new() },
        orrery_harness::StoreChoice::default(),
    );
    if let Some(dir) = &cli.state_dir {
        config.state_dir = dir.clone();
    }
    config.policy = Some(std::sync::Arc::new(layers::rules(cli, &resolved)));
    let net = orrery_harness::build::mcp_net_for(&config).unwrap_or_else(|e| fail(Exit::Kernel, e));
    let store = orrery_harness::features::grant_store_for(&config.state_dir, "", &[]);
    let rt = crate::cmd::session::runtime();
    let signed = rt.block_on(orrery_harness::mcp::login(spec, store, &net, |url| {
        eprintln!(
            "Open this page to sign in to `{server}`:

  {url}

Waiting for the answer..."
        );
    }));
    match signed {
        Ok(()) => {
            eprintln!("{} signed in to `{server}`", style::good("ok"));
            Exit::Ok.exit()
        }
        Err(why) => fail_with(
            Exit::Kernel,
            &style::Report::failure(format!("could not sign in to `{server}`: {why}"))
                .step("try again", format!("orrery mcp login {server}")),
        ),
    }
}

/// Every declared server, with the layer that declared it and its health.
fn list(cli: &Cli) -> ! {
    let specs = declared(cli);
    if specs.is_empty() {
        style::Report::warning("no MCP servers declared")
            .step("declare one", "[mcp_servers.<name>] in a config layer")
            .step(
                "see which layers are in force",
                "orrery config explain mcp_servers",
            )
            .eprint();
        Exit::Ok.exit();
    }
    // Discovery, and nothing more: `Servers::discover` starts no process, which
    // is the §4.11 rule this command has to respect to be worth reading.
    let servers = Servers::discover(specs);
    let json = layers::wants_json(cli);
    let mut rows: Vec<[String; 4]> = Vec::new();
    for spec in servers.discovered() {
        // A name that is not a legal ext id is a config error, and it is the
        // one thing worth failing over here: everything downstream — the
        // namespace, the policy rule, the audit line — is that id.
        let ext = orrery_mcp::ext_id(&spec.name).unwrap_or_else(|e| fail(Exit::Usage, e));
        let health = servers
            .health(&spec.name)
            .map_or_else(|| "unknown".to_owned(), |h| format!("{h:?}").to_lowercase());
        if json {
            println!(
                "{}",
                serde_json::json!({
                    "server": spec.name,
                    "ext": ext.to_string(),
                    "layer": format!("{:?}", spec.layer).to_lowercase(),
                    "transport": transport_word(spec),
                    "health": health,
                })
            );
        } else {
            rows.push([
                spec.name.clone(),
                transport_word(spec).to_owned(),
                health,
                ext.to_string(),
            ]);
        }
    }
    debug_assert_eq!(servers.started(), 0, "listing starts no processes");
    if !json {
        table(&rows);
    }
    Exit::Ok.exit()
}

/// The listing as columns under a header.
///
/// `{:<20} {:<8} {:<10}` was three guesses at how long a server name, a
/// transport and a health word get, and a name of 21 characters pushed every
/// column after it one place right for that row only. These are measured.
///
/// Measured on the **unpainted** text, and painted **after** padding: an escape
/// byte has length in a `String` and no width on screen, so a cell padded once
/// it is coloured is indented by the size of its own colour codes.
fn table(rows: &[[String; 4]]) {
    const HEADERS: [&str; 4] = ["SERVER", "TRANSPORT", "HEALTH", "EXT"];
    let width = |i: usize| {
        rows.iter()
            .map(|r| r[i].len())
            .chain([HEADERS[i].len()])
            .max()
            .unwrap_or(0)
    };
    let (server_w, transport_w, health_w) = (width(0), width(1), width(2));

    println!(
        "{}  {}  {}  {}",
        style::strong(&format!("{:<w$}", HEADERS[0], w = server_w)),
        style::strong(&format!("{:<w$}", HEADERS[1], w = transport_w)),
        style::strong(&format!("{:<w$}", HEADERS[2], w = health_w)),
        style::strong(HEADERS[3])
    );
    for row in rows {
        println!(
            "{}  {}  {}  {}",
            style::id(&format!("{:<w$}", row[0], w = server_w)),
            style::quiet(&format!("{:<w$}", row[1], w = transport_w)),
            health_cell(&row[2], health_w),
            style::id(&row[3])
        );
    }
}

/// The health word, coloured by what it means rather than by where it is.
///
/// `discovered` is quiet on purpose: it is the ordinary state of every server
/// in this listing, because §4.11 says listing starts no process. Green here
/// would read as "connected", which is exactly what this command did not do.
fn health_cell(health: &str, width: usize) -> String {
    let cell = format!("{health:<width$}");
    match health {
        "discovered" => style::quiet(&cell),
        "unknown" => style::caution(&cell),
        h if h.contains("fail") || h.contains("error") => style::bad(&cell),
        _ => style::good(&cell),
    }
}

/// Connect to one server and print what it offers.
fn tools(cli: &Cli, server: &str) -> ! {
    let specs = declared(cli);
    let servers = Servers::discover(specs);
    if servers.spec(server).is_none() {
        fail_with(
            Exit::Usage,
            &style::Report::failure(format!("no MCP server `{server}` is declared"))
                .step("see what is", "orrery mcp list"),
        );
    }

    let rt = crate::cmd::session::runtime();
    let client = rt
        .block_on(servers.connect(server))
        .unwrap_or_else(|e| fail(Exit::Kernel, e));
    let tools = rt
        .block_on(client.list_tools())
        .unwrap_or_else(|e| fail(Exit::Kernel, e));

    let json = layers::wants_json(cli);
    let mut rows: Vec<(String, String)> = Vec::new();
    for tool in &tools {
        let r#ref =
            orrery_mcp::tool_ref(server, &tool.name).unwrap_or_else(|e| fail(Exit::Kernel, e));
        if json {
            println!(
                "{}",
                serde_json::json!({
                    // The namespaced ref, because that is the name a policy rule
                    // and an audit record will both use. There is no MCP-shaped
                    // table anywhere; an MCP tool is a `ToolRef` like any other.
                    "ref": r#ref.to_string(),
                    "name": tool.name,
                    "description": tool.description,
                    "input_schema": tool.input_schema,
                })
            );
        } else {
            rows.push((
                r#ref.to_string(),
                tool.description
                    .lines()
                    .next()
                    .unwrap_or_default()
                    .to_owned(),
            ));
        }
    }
    if tools.is_empty() {
        style::Report::warning(format!("`{server}` offers no tools"))
            .note("it started and answered; there is simply nothing in it")
            .eprint();
        Exit::Ok.exit();
    }
    if !json {
        // The namespaced ref is what a policy rule and an audit record will
        // both name, so it is the thing set apart to be copied.
        let tool_w = rows
            .iter()
            .map(|(r, _)| r.len())
            .chain(["TOOL".len()])
            .max()
            .unwrap_or(0);
        println!(
            "{}  {}",
            style::strong(&format!("{:<w$}", "TOOL", w = tool_w)),
            style::strong("DESCRIPTION")
        );
        for (r#ref, description) in &rows {
            println!(
                "{}  {}",
                style::command(&format!("{:<w$}", r#ref, w = tool_w)),
                style::quiet(description)
            );
        }
    }
    Exit::Ok.exit()
}

/// The servers configuration declares, newest layer first.
///
/// Read out of the resolved layers rather than out of a running session,
/// because asking what is declared must work with no model in sight — the same
/// rule `permissions explain` and `config explain` follow.
fn declared(cli: &Cli) -> Vec<ServerSpec> {
    declared_in(&layers::resolve(cli))
}

/// The same, off layers somebody has already resolved.
///
/// `cmd::setup` calls this: what a turn can reach and what `orrery mcp list`
/// prints have to be the one set, read once, or the listing is theatre - which
/// is exactly what it was, because `orrery-harness` depended on `orrery-mcp`
/// for nothing and the run path had never heard of any of these servers.
pub(crate) fn declared_in(resolved: &orrery_config::ResolvedConfig) -> Vec<ServerSpec> {
    let effective = resolved.values.effective();
    let Some(tables) = effective.get("mcp_servers").and_then(toml::Value::as_table) else {
        return Vec::new();
    };
    // The profile's `env` (decision 0060 §1); what the process has wins. A
    // header written `"$VAR"` reads from the same place.
    let env: BTreeMap<String, String> = resolved
        .profile
        .env_vars(|n| std::env::var(n).ok())
        .into_iter()
        .collect();
    let lookup = |name: &str| std::env::var(name).ok().or_else(|| env.get(name).cloned());

    let mut out = Vec::new();
    for (name, table) in tables {
        let layer = ["command", "url"]
            .iter()
            .find_map(|f| resolved.values.winner(&format!("mcp_servers.{name}.{f}")))
            .map_or(Layer::Project, |s| s.origin.layer);
        let table = serde_json::to_value(table).unwrap_or_default();
        let mut spec = match orrery_mcp::config::server_from_table(
            name,
            &table,
            layer,
            Some(resolved.root.clone()),
            lookup,
        ) {
            Ok(spec) => spec,
            Err(e) => {
                // Reported rather than skipped silently: a server nobody can
                // reach is exactly what `orrery mcp list` is for.
                style::Report::warning(e.to_string()).eprint();
                continue;
            }
        };
        if let orrery_mcp::TransportSpec::Stdio(stdio) = &mut spec.transport {
            stdio.env.extend(env.clone());
        }
        out.push(spec);
    }
    // A profile naming `mcp.<name>` extensions runs only those (decision 0060 §2).
    out.retain(|s| resolved.profile.admits_mcp(&s.name));
    out
}

/// How a server is reached, in one word.
fn transport_word(spec: &ServerSpec) -> &'static str {
    match spec.transport {
        orrery_mcp::TransportSpec::Stdio(_) => "stdio",
        _ => "http",
    }
}

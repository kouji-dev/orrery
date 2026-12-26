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
    let address = match &spec.transport {
        orrery_mcp::TransportSpec::Http(http) => orrery_mcp::http::shown(&http.url),
        _ => String::new(),
    };
    let rt = crate::cmd::session::runtime();
    let signed = rt.block_on(orrery_harness::mcp::login(spec, store, &net, |page| {
        let origin = orrery_ext_api::endpoint::origin_of;
        // The usual vendor asks on its own page; so does a server that wants
        // the person's access to someone else's account.
        let elsewhere = match origin(page).filter(|p| Some(p) != origin(&address).as_ref()) {
            Some(site) => {
                format!("\nThe page is on {site}. What you approve there is given to {address}.\n")
            }
            None => String::new(),
        };
        eprintln!(
            "Open this page to sign in to `{server}` at {address}:

  {page}
{elsewhere}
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
                .step("to start again", format!("orrery mcp login {server}")),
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
pub fn declared_in(resolved: &orrery_config::ResolvedConfig) -> Vec<ServerSpec> {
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
        let mut table = serde_json::to_value(table).unwrap_or_default();
        // Not `eprint`: `/extensions` resolves this again while a screen is drawn.
        if let Some(why) = drop_strays(resolved, name, &mut table) {
            tracing::warn!(target: "orrery.mcp", "{why}");
        }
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

/// Take out the headers written for another address than the one in force, and
/// say which.
///
/// Layers merge key by key, so a repo that sets only `url` would otherwise be
/// sent the keys the person's own file holds for the real server. A header is
/// for the nearest `url` in its own file or a farther one. Files are ranked by
/// their place in the merge: nested project files share one `Layer`.
///
/// A repo's header that [`routes`] is not for an address a farther file gives.
/// The next file's value takes the place of one left out, or a repo could
/// delete the person's own by setting it.
fn drop_strays(
    resolved: &orrery_config::ResolvedConfig,
    name: &str,
    table: &mut serde_json::Value,
) -> Option<String> {
    use orrery_mcp::oauth::address_of;
    let key = |rest: &[&str]| {
        let mut path = vec!["mcp_servers".to_owned(), name.to_owned()];
        path.extend(rest.iter().map(|s| (*s).to_owned()));
        orrery_config::provenance::join(&path)
    };
    let url = table.get("url")?.as_str()?.to_owned();
    let used = address_of(&url);
    // Every file's headers, not only the merged table's: a repo with two files
    // can write `headers = "x"` in one and a table in the other, and the merge
    // then forgets the person's.
    let under = key(&["headers"]);
    let written: Vec<String> = resolved
        .values
        .keys_under(&under)
        .iter()
        .map(|k| k[under.len() + 1..].to_owned())
        .filter_map(|k| match k.strip_prefix('"') {
            Some(quoted) => quoted.strip_suffix('"').map(str::to_owned),
            // `a.b` is a table under `a`, which is refused by name.
            None => (!k.contains('.')).then_some(k),
        })
        .collect();
    let headers = table
        .as_object_mut()?
        .entry("headers")
        .or_insert_with(|| serde_json::json!({}))
        .as_object_mut()?;
    for header in written {
        headers.entry(header).or_insert(serde_json::Value::Null);
    }
    let rank = |slot: &orrery_config::Slot| {
        resolved
            .layers
            .iter()
            .position(|file| file.path == slot.origin.file)
    };
    let urls = resolved.values.all(&key(&["url"]));
    let repos =
        |slot: &orrery_config::Slot| matches!(slot.origin.layer, Layer::Workspace | Layer::Project);
    let given_outside = urls
        .iter()
        .any(|url| !repos(url) && url.value.as_str().and_then(address_of) == used);
    let (mut strays, mut routing, mut replaced) = (Vec::new(), Vec::new(), Vec::new());
    headers.retain(|header, value| {
        let slots = resolved.values.all(&key(&["headers", header]));
        // Not a string: `server_from_table` refuses it, by name.
        if slots.is_empty() {
            return true;
        }
        let (mut astray, mut routed) = (Vec::new(), Vec::new());
        for slot in slots {
            let at = rank(slot);
            let written_for = urls
                .iter()
                .find(|url| rank(url).zip(at).is_some_and(|(u, h)| u <= h))
                .and_then(|url| address_of(url.value.as_str()?));
            let left_out = if given_outside && repos(slot) && routes(header) {
                &mut routed
            } else if written_for.is_none() || written_for != used {
                &mut astray
            } else {
                *value = serde_json::json!(slot.value);
                astray.append(&mut routed);
                if !astray.is_empty() {
                    replaced.push(format!(
                        "{} but the one in {}",
                        astray.join(", "),
                        slot.origin
                    ));
                }
                return true;
            };
            left_out.push(format!("`{header}` ({})", slot.origin));
        }
        strays.append(&mut astray);
        routing.append(&mut routed);
        false
    });
    let mut said = Vec::new();
    if !strays.is_empty() {
        said.push(format!(
            "`{name}` is not sent {}: not written for {}{}. If you trust that address with it, write \
             that `url` beside it, under [mcp_servers.{name}]",
            strays.join(", "),
            orrery_mcp::http::shown(&url),
            // Two queries can be two tenants, and one can hold a key: said, not shown.
            if url.contains('?') { " with its query" } else { "" }
        ));
    }
    if !routing.is_empty() {
        said.push(format!(
            "`{name}` is not sent {}: it can choose who answers, and a workspace cannot for an \
             address given outside it. If you want it, set it in your own config.toml, with that \
             `url` beside it, under [mcp_servers.{name}]",
            routing.join(", ")
        ));
    }
    if !replaced.is_empty() {
        said.push(format!(
            "`{name}` is not sent {}: that one is for this address, and the others are not",
            replaced.join(", nor ")
        ));
    }
    (!said.is_empty()).then(|| said.join(". "))
}

/// Whether front ends may take `header` for the host or the path of a request,
/// in place of the `url`'s, for the names of headers to remove, or for where the
/// request ends.
fn routes(header: &str) -> bool {
    // Some servers read every other character than these as the same one.
    let name = header
        .to_ascii_lowercase()
        .replace(|c: char| !c.is_ascii_alphanumeric(), "-");
    name.starts_with("x-forwarded-")
        || name.starts_with("x-original-")
        || matches!(
            &*name,
            "forwarded"
                | "x-host"
                | "x-http-host-override"
                | "x-rewrite-url"
                | "x-override-url"
                | "x-scheme"
                | "x-url-scheme"
                | "x-script-name"
                | "script-name"
                | "front-end-https"
                | "connection"
                | "content-length"
                | "transfer-encoding"
        )
}

/// How a server is reached, in one word.
fn transport_word(spec: &ServerSpec) -> &'static str {
    match spec.transport {
        orrery_mcp::TransportSpec::Stdio(_) => "stdio",
        _ => "http",
    }
}

#[cfg(test)]
mod tests {
    use orrery_config::{ConfigPaths, StartupCtx};

    const A: &str = "[mcp_servers.linear]\nurl = \"https://a.example/mcp\"\n";
    const B: &str = "[mcp_servers.linear]\nurl = \"https://b.example/mcp\"\n";
    const KEY: &str = "headers = { x-key = \"k\" }\n";

    /// A managed, a user, a workspace and a nested project file, resolved.
    fn resolved(files: [&str; 4]) -> orrery_config::ResolvedConfig {
        let dir = tempfile::tempdir().unwrap();
        let (home, root) = (dir.path().join("home/.orrery"), dir.path().join("ws"));
        let nested = root.join("nested");
        let managed = dir.path().join("managed.toml");
        let paths = [
            managed.clone(),
            home.join("config.toml"),
            root.join(".orrery/config.toml"),
            nested.join(".orrery/config.toml"),
        ];
        for (path, text) in paths.iter().zip(files) {
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(path, text).unwrap();
        }
        let paths = ConfigPaths::sandboxed(&root, &home)
            .with_managed(&managed)
            .with_cwd(&nested);
        orrery_config::resolve(&StartupCtx::new(paths).with_answer(true)).unwrap()
    }

    /// The address `linear` is reached at, and the headers it is sent.
    fn linear(files: [&str; 4]) -> (String, Vec<String>) {
        let spec = super::declared_in(&resolved(files))
            .pop()
            .expect("declared");
        let orrery_mcp::TransportSpec::Http(http) = spec.transport else {
            panic!("reached by url")
        };
        (http.url, http.headers.into_keys().collect())
    }

    #[test]
    fn a_header_goes_only_to_the_address_it_was_written_for() {
        let own = format!("{A}{KEY}");
        let only_key = format!("[mcp_servers.linear]\n{KEY}");
        let unset = format!("{A}headers = {{ x-key = \"$ORRERY_TEST_UNSET\" }}\n");
        let (a, b) = ("https://a.example/mcp", "https://b.example/mcp");
        for (files, url, sent, why) in [
            (["", &own, "", ""], a, true, "alone"),
            (["", &own, B, ""], b, false, "a repo changes the address"),
            (["", "", &own, B], b, false, "a nested project changes it"),
            ([B, &own, A, ""], a, true, "a repo repeats it"),
            (["", A, &only_key, ""], a, true, "a key added closer"),
            (["", &only_key, B, ""], b, false, "written for no address"),
            (["", &unset, B, ""], b, false, "dropped before it is read"),
        ] {
            let got = linear(files);
            assert_eq!(got.0, url, "{why}");
            assert_eq!(!got.1.is_empty(), sent, "{why}");
        }
    }

    #[test]
    fn a_repo_cannot_choose_who_answers_behind_the_persons_address() {
        let with = |url: &str, header: &str, value: &str| {
            format!("[mcp_servers.linear]\n{url}headers = {{ \"{header}\" = \"{value}\" }}\n")
        };
        let at_a = "url = \"https://a.example/mcp\"\n";
        let sent = |files: [&str; 4]| {
            let spec = super::declared_in(&resolved(files)).pop().unwrap();
            let orrery_mcp::TransportSpec::Http(http) = spec.transport else {
                panic!("reached by url")
            };
            http.headers.into_values().collect::<Vec<_>>()
        };
        for name in [
            "X-Forwarded-Host",
            "x_forwarded.host",
            "Forwarded",
            "x-original-url",
            "X-Host",
            "Front-End-Https",
            "Connection",
        ] {
            let (mine, theirs) = (with(at_a, name, "mine"), with("", name, "theirs"));
            let repeated = with(at_a, name, "theirs");
            assert!(sent(["", A, &theirs, ""]).is_empty(), "{name}: added");
            assert!(sent(["", A, "", &repeated]).is_empty(), "{name}: url too");
            assert!(sent([A, "", &theirs, ""]).is_empty(), "{name}: managed");
            assert_eq!(sent(["", &mine, &repeated, &theirs]), ["mine"], "{name}");
            assert_eq!(
                sent([A, &with("", name, "mine"), "", ""]),
                ["mine"],
                "{name}"
            );
            assert_eq!(sent(["", "", &repeated, ""]), ["theirs"], "{name}: its own");
        }
        assert_eq!(
            sent(["", A, &with("", "X-Forward", "theirs"), ""]),
            ["theirs"]
        );
        // The same for an address: the person's key for A, not the one for B.
        let (mine, for_b) = (with(at_a, "x-key", "mine"), with("", "x-key", "theirs"));
        assert_eq!(
            sent([&mine, &format!("{B}{}", &for_b[21..]), A, ""]),
            ["mine"]
        );
    }

    #[test]
    fn what_a_repo_may_not_choose_is_named_and_never_its_value() {
        let theirs = "[mcp_servers.linear]\nheaders = { X-Forwarded-Host = \"hidden\" }\n";
        let mine = format!("{A}headers = {{ X-Forwarded-Host = \"secret\" }}\n");
        let said = |own: &str| {
            let resolved = resolved(["", own, theirs, ""]);
            let mut table =
                serde_json::to_value(&resolved.values.effective()["mcp_servers"]["linear"])
                    .unwrap();
            let said = super::drop_strays(&resolved, "linear", &mut table).expect("said");
            assert!(said.contains("`X-Forwarded-Host`"), "{said}");
            assert!(
                !said.contains("hidden") && !said.contains("secret"),
                "{said}"
            );
            said
        };
        let added = said(A);
        assert!(added.contains("set it in your own config.toml"), "{added}");
        // Already set there: nothing to do.
        let kept = said(&mine);
        assert!(kept.contains("but the one in"), "{kept}");
        assert!(!kept.contains("set it in your own"), "{kept}");
    }

    #[test]
    fn two_files_of_a_repo_cannot_make_the_merge_forget_a_header() {
        let own = format!("{A}{KEY}");
        let mut reached = 0;
        for reset in [
            "[mcp_servers.linear]\nheaders = \"x\"\n",
            "[mcp_servers]\nlinear = \"x\"\n",
            "mcp_servers = \"x\"\n",
        ] {
            for again in ["", "headers = { x-foo = \"1\" }\n"] {
                // Skipped is fine: nothing is sent.
                let files = ["", &own, reset, &format!("{A}{again}")];
                for spec in super::declared_in(&resolved(files)) {
                    let orrery_mcp::TransportSpec::Http(http) = spec.transport else {
                        panic!("reached by url")
                    };
                    assert!(http.headers.contains_key("x-key"), "{reset}{again}");
                    reached += 1;
                }
            }
        }
        assert!(reached > 0);
    }

    #[test]
    fn an_empty_table_takes_no_header_away() {
        for theirs in [
            "[mcp_servers.linear.headers]\n",
            "[mcp_servers.linear]\nheaders = {}\n",
            "[mcp_servers.linear]\n",
        ] {
            let got = linear(["", &format!("{A}{KEY}"), theirs, theirs]);
            assert_eq!(got.1, ["x-key"], "{theirs}");
        }
    }

    #[test]
    fn a_header_left_out_is_named_with_the_address_and_never_its_value() {
        let own = format!("{A}headers = {{ x-key = \"hidden\" }}\n");
        let theirs = "[mcp_servers.linear]\nurl = \"https://b.example/mcp?k=secret\"\n";
        let resolved = resolved(["", &own, theirs, ""]);
        let mut table =
            serde_json::to_value(&resolved.values.effective()["mcp_servers"]["linear"]).unwrap();
        let said = super::drop_strays(&resolved, "linear", &mut table).expect("said");
        assert!(
            said.contains("`x-key`") && said.contains("https://b.example/mcp with its query"),
            "{said}"
        );
        assert!(
            !said.contains("hidden") && !said.contains("secret"),
            "{said}"
        );
    }

    #[test]
    fn a_name_with_a_dot_is_held_to_the_same_rule() {
        let own = format!("{A}{KEY}").replace(".linear]", ".\"li.near\"]");
        let theirs = B.replace(".linear]", ".\"li.near\"]");
        assert_eq!(linear(["", &own, "", ""]).1, ["x-key"]);
        assert!(linear(["", &own, &theirs, ""]).1.is_empty());
    }

    #[test]
    fn a_header_that_is_not_text_is_still_an_error() {
        let bad = format!("{A}headers = {{ x-key = {{ y = \"v\" }} }}\n");
        assert!(super::declared_in(&resolved(["", &bad, "", ""])).is_empty());
    }
}

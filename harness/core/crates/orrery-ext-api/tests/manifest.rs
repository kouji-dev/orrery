//! The manifest is the contract. Everything here is a rule a third-party
//! extension will be held to, so every one of them is asserted rather than
//! documented.

use orrery_ext_api::manifest::{ExtensionManifest, ManifestError, Requirement, RuntimeKind};
use orrery_proto::{Aspect, ContributionKind, LoadStage};

/// The manifest as the plan writes it: everything under `[extension]`.
const CANONICAL: &str = r#"
[extension]
api     = "orrery-ext/1"
name    = "buildgraph"
version = "1.2.0"
runtime = "native"

[provides]
tools = ["impacted", "deps"]

[requires]
read  = ["$WORKSPACE/**"]
spawn = ["java"]
net   = false
"#;

#[test]
fn unknown_major_is_refused() {
    let src = CANONICAL.replace("orrery-ext/1", "orrery-ext/2");
    let err = ExtensionManifest::from_toml_str(&src, "buildgraph/orrery.toml")
        .expect_err("an api major this build does not know must not load");

    assert!(
        matches!(err, ManifestError::UnknownApi { found: 2, .. }),
        "expected UnknownApi, got {err:?}"
    );
    assert_eq!(
        err.stage(),
        LoadStage::Manifest,
        "a refused manifest fails at the manifest stage, not later"
    );
    assert!(
        err.to_string().contains("buildgraph/orrery.toml"),
        "the error names the file: {err}"
    );
}

#[test]
fn a_manifest_that_is_not_toml_names_the_file() {
    let err = ExtensionManifest::from_toml_str("{{{", "broken/orrery.toml").unwrap_err();
    assert_eq!(err.stage(), LoadStage::Manifest);
    assert!(err.to_string().contains("broken/orrery.toml"));
}

#[test]
fn provides_round_trips() {
    let src = r#"
[extension]
api     = "orrery-ext/1"
name    = "everything"
version = "0.1.0"
runtime = "native"

[provides]
tools        = ["a"]
providers    = ["b"]
agents       = ["c"]
workflows    = ["d"]
interceptors = ["e"]
lifecycle    = ["f"]
graders      = ["g"]
commands     = ["h"]
views        = ["i"]
renderers    = ["j"]
skills       = ["k"]
mcp          = ["l"]
memory      = "m"
session     = "n"
permissions = "o"
router      = "p"
"#;
    let m = ExtensionManifest::from_toml_str(src, "everything/orrery.toml").unwrap();

    assert_eq!(m.provides.tools, ["a"]);
    assert_eq!(m.provides.providers, ["b"]);
    assert_eq!(m.provides.agents, ["c"]);
    assert_eq!(m.provides.workflows, ["d"]);
    assert_eq!(m.provides.interceptors, ["e"]);
    assert_eq!(m.provides.lifecycle, ["f"]);
    assert_eq!(m.provides.graders, ["g"]);
    assert_eq!(m.provides.commands, ["h"]);
    assert_eq!(m.provides.views, ["i"]);
    assert_eq!(m.provides.renderers, ["j"]);
    assert_eq!(m.provides.skills, ["k"]);
    assert_eq!(m.provides.mcp, ["l"]);
    assert_eq!(m.provides.memory.as_deref(), Some("m"));
    assert_eq!(m.provides.session.as_deref(), Some("n"));
    assert_eq!(m.provides.permissions.as_deref(), Some("o"));
    assert_eq!(m.provides.router.as_deref(), Some("p"));

    // The field list and the contribution kinds are generated from one macro
    // invocation, so they cannot drift. Every field that has a kind today
    // appears once, named.
    let kinds: Vec<(ContributionKind, &str)> = m
        .provides
        .contributions()
        .iter()
        .map(|c| (c.kind, c.name.clone()))
        .map(|(k, n)| (k, Box::leak(n.into_boxed_str()) as &str))
        .collect();
    assert!(kinds.contains(&(ContributionKind::Tool, "a")));
    assert!(kinds.contains(&(ContributionKind::Provider, "b")));
    assert!(kinds.contains(&(ContributionKind::Grader, "g")));
    assert!(kinds.contains(&(ContributionKind::Command, "h")));
    assert!(kinds.contains(&(ContributionKind::View, "i")));
    assert!(kinds.contains(&(ContributionKind::Renderer, "j")));
    assert!(kinds.contains(&(ContributionKind::Skill, "k")));
    assert!(kinds.contains(&(ContributionKind::Memory, "m")));
    assert!(kinds.contains(&(ContributionKind::SessionStore, "n")));
    assert!(kinds.contains(&(ContributionKind::Router, "p")));
}

#[test]
fn an_unknown_provides_field_is_an_error_not_a_shrug() {
    let src = CANONICAL.replace("tools = [\"impacted\", \"deps\"]", "toolz = [\"impacted\"]");
    let err = ExtensionManifest::from_toml_str(&src, "typo/orrery.toml").unwrap_err();
    assert_eq!(err.stage(), LoadStage::Manifest);
    assert!(err.to_string().contains("toolz"), "{err}");
}

#[test]
fn requires_becomes_capabilities() {
    let m = ExtensionManifest::from_toml_str(CANONICAL, "buildgraph/orrery.toml").unwrap();
    let caps = m.capabilities();

    let read = caps
        .iter()
        .find(|c| c.aspect == Aspect::Read)
        .expect("read is required");
    assert_eq!(read.scope, ["$WORKSPACE/**"]);

    let spawn = caps
        .iter()
        .find(|c| c.aspect == Aspect::Spawn)
        .expect("spawn is required");
    assert_eq!(spawn.scope, ["java"]);

    assert!(
        !caps.iter().any(|c| c.aspect == Aspect::Net),
        "`net = false` asks for nothing, it does not ask for everything"
    );

    // And the other direction: a bare `true` is the unqualified capability.
    let src = CANONICAL.replace("net   = false", "net   = true");
    let m = ExtensionManifest::from_toml_str(&src, "buildgraph/orrery.toml").unwrap();
    let net = m
        .capabilities()
        .into_iter()
        .find(|c| c.aspect == Aspect::Net)
        .expect("`net = true` is the whole aspect");
    assert!(net.scope.is_empty(), "empty scope means unqualified");
    assert_eq!(
        m.requires.get(&Aspect::Net),
        Some(&Requirement::Unqualified(true))
    );
}

#[test]
fn process_required_for_process_runtime() {
    let src = CANONICAL.replace(r#"runtime = "native""#, r#"runtime = "process""#);
    let err = ExtensionManifest::from_toml_str(&src, "buildgraph/orrery.toml").unwrap_err();

    assert!(matches!(err, ManifestError::ProcessSpecMissing { .. }));
    assert_eq!(err.stage(), LoadStage::Manifest);
    assert!(
        err.to_string().contains("buildgraph/orrery.toml"),
        "the error names the file so a person can go and fix it: {err}"
    );

    let with_spec = format!(
        "{src}\n[process]\ncommand = \"./bin/buildgraph-server\"\nprotocol = \"orrery-ext/1\"\n"
    );
    let m = ExtensionManifest::from_toml_str(&with_spec, "buildgraph/orrery.toml").unwrap();
    assert_eq!(m.runtime, RuntimeKind::Process);
    assert_eq!(m.process.unwrap().command, "./bin/buildgraph-server");
}

/// The eleven first-party bundles were scaffolded before this parser existed,
/// with `api`/`runtime` at the top level and `[extension] id`. One parser reads
/// both spellings; see `ExtensionManifest`'s docs.
#[test]
fn the_scaffolded_first_party_spelling_parses_too() {
    let src = r#"
api = "orrery-ext/1"
runtime = "native"

[extension]
id = "builtin"
version = "0.0.0"

[provides]
tools = ["read", "write"]

[requires]
read = ["$WORKSPACE/**"]
"#;
    let m = ExtensionManifest::from_toml_str(src, "builtin/orrery.toml").unwrap();
    assert_eq!(m.name.as_str(), "builtin");
    assert_eq!(m.runtime, RuntimeKind::Native);
    assert_eq!(m.api.major, 1);
}

#[test]
fn every_shipped_first_party_manifest_parses() {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../../extensions/crates")
        .canonicalize()
        .expect("the extensions tree is where the workspace says it is");

    let mut seen = 0;
    for entry in std::fs::read_dir(&root).unwrap() {
        let manifest = entry.unwrap().path().join("orrery.toml");
        if !manifest.exists() {
            continue;
        }
        ExtensionManifest::from_path(&manifest)
            .unwrap_or_else(|e| panic!("{}: {e}", manifest.display()));
        seen += 1;
    }
    assert!(seen >= 5, "expected the first-party bundles, found {seen}");
}

/// **The rule, as a manifest sees it.** A runtime core has never heard of is a
/// name core carries, not a parse error. `runtime = "deno"` is what somebody
/// who built a Deno extension host writes, and nothing about this build has to
/// change for them to write it.
#[test]
fn a_runtime_core_never_heard_of_round_trips() {
    let src = CANONICAL.replace(r#"runtime = "native""#, r#"runtime = "deno""#);
    let m = ExtensionManifest::from_toml_str(&src, "buildgraph/orrery.toml")
        .expect("a runtime this build does not implement still parses");

    assert_eq!(m.runtime, RuntimeKind::Custom("deno".to_owned()));
    assert_eq!(
        m.runtime.to_string(),
        "deno",
        "what it says is what it was written as"
    );

    let wire = serde_json::to_string(&m.runtime).expect("it serialises");
    assert_eq!(wire, "\"deno\"");
    let back: RuntimeKind = serde_json::from_str(&wire).expect("it deserialises");
    assert_eq!(back, m.runtime, "one string, out and back");
}

/// The five named runtimes did not move. Adding the escape hatch changed no
/// manifest already in the tree, which is why the api major stays
/// `orrery-ext/1`.
#[test]
fn the_named_runtimes_still_parse_to_their_variants() {
    for (spelling, expected) in [
        ("native", RuntimeKind::Native),
        ("wasm", RuntimeKind::Wasm),
        ("node", RuntimeKind::Node),
        ("python", RuntimeKind::Python),
    ] {
        let src = CANONICAL.replace(
            r#"runtime = "native""#,
            &format!(r#"runtime = "{spelling}""#),
        );
        let m = ExtensionManifest::from_toml_str(&src, "buildgraph/orrery.toml")
            .unwrap_or_else(|e| panic!("`{spelling}`: {e}"));
        assert_eq!(m.runtime, expected, "`{spelling}`");
        assert_eq!(m.runtime.to_string(), spelling);
        assert_eq!(m.api.to_string(), "orrery-ext/1", "no version bump");
    }
}

/// A runtime with no name is the one string that is not a runtime.
#[test]
fn an_empty_runtime_name_is_refused() {
    let src = CANONICAL.replace(r#"runtime = "native""#, r#"runtime = """#);
    let err = ExtensionManifest::from_toml_str(&src, "buildgraph/orrery.toml")
        .expect_err("`` names nothing");
    assert_eq!(err.stage(), LoadStage::Manifest);
    assert!(err.to_string().contains("buildgraph/orrery.toml"), "{err}");
}

/// The manifest-time rule that survived: only `process` implies a `[process]`
/// table. A `Custom` runtime is not asked the question here, because the
/// registry has not been consulted yet and there is no honest answer.
#[test]
fn only_process_needs_a_process_table_at_manifest_time() {
    let src = CANONICAL.replace(r#"runtime = "native""#, r#"runtime = "deno""#);
    let m = ExtensionManifest::from_toml_str(&src, "buildgraph/orrery.toml")
        .expect("a custom runtime with no [process] table parses");
    assert!(m.process.is_none());

    let src = CANONICAL.replace(r#"runtime = "native""#, r#"runtime = "process""#);
    ExtensionManifest::from_toml_str(&src, "buildgraph/orrery.toml")
        .expect_err("`process` is the one that implies a table");
}

// ---- plan 36 task 1: clients, elements, [grants] client ----

const CLIENT_PKG: &str = r#"
[extension]
api     = "orrery-ext/1"
name    = "acme-ui"
version = "0.1.0"
runtime = "node"

[[provides.clients]]
id    = "acme"
label = "Acme TUI"
role  = "human"
entry = "dist/client.js"
draws = ["consent", "toast"]

[[provides.elements]]
id       = "acme.card"
fallback = "card"
fixture  = "fixtures/card.json"

[grants]
client = ["draw", "consent", "tty"]
"#;

fn refused(src: &str) -> String {
    ExtensionManifest::from_toml_str(src, "acme-ui/orrery.toml")
        .expect_err("this manifest must be refused")
        .to_string()
}

#[test]
fn a_client_package_parses_with_its_elements_and_grants() {
    use orrery_ext_api::manifest::{ClientGrant, ClientRole};
    let m = ExtensionManifest::from_toml_str(CLIENT_PKG, "acme-ui/orrery.toml").unwrap();
    let c = &m.provides.clients[0];
    assert_eq!(c.id, "acme");
    assert_eq!(c.label.as_deref(), Some("Acme TUI"));
    assert_eq!(c.role, ClientRole::Human);
    assert_eq!(c.entry, "dist/client.js");
    assert_eq!(c.draws, vec!["consent", "toast"]);
    assert_eq!(m.provides.elements[0].id, "acme.card");
    assert_eq!(m.provides.elements[0].fallback, "card");
    assert_eq!(
        m.grants.client,
        vec![ClientGrant::Draw, ClientGrant::Consent, ClientGrant::Tty]
    );
    assert!(!m.provides.is_empty());
}

#[test]
fn a_client_without_the_draw_grant_names_the_fix() {
    let err = refused(&CLIENT_PKG.replace("[\"draw\", \"consent\", \"tty\"]", "[\"tty\"]"));
    assert!(err.contains("acme-ui/orrery.toml"), "{err}");
    assert!(
        err.contains("client = [\"draw\"]"),
        "the fix is in the message: {err}"
    );
    let none = CLIENT_PKG.replace("[grants]\nclient = [\"draw\", \"consent\", \"tty\"]\n", "");
    assert!(refused(&none).contains("[grants]"), "no [grants] at all");
}

#[test]
fn an_unknown_grant_lists_the_ones_that_exist() {
    let err = refused(&CLIENT_PKG.replace("\"tty\"", "\"root\""));
    assert!(err.contains("`root`"), "{err}");
    assert!(
        err.contains("draw") && err.contains("consent") && err.contains("tty"),
        "{err}"
    );
}

#[test]
fn an_unknown_role_lists_the_ones_that_exist() {
    let err = refused(&CLIENT_PKG.replace("\"human\"", "\"robot\""));
    assert!(err.contains("`robot`"), "{err}");
    assert!(
        err.contains("human") && err.contains("machine") && err.contains("named"),
        "{err}"
    );
}

#[test]
fn a_grant_with_no_client_is_refused() {
    let src = CANONICAL.to_owned() + "\n[grants]\nclient = [\"draw\"]\n";
    assert!(
        refused(&src).contains("provides no client"),
        "{}",
        refused(&src)
    );
}

#[test]
fn client_ids_and_entries_are_checked() {
    let dup = CLIENT_PKG.to_owned()
        + "\n[[provides.clients]]\nid = \"acme\"\nrole = \"named\"\nentry = \"x\"\n";
    assert!(refused(&dup).contains("twice"), "{}", refused(&dup));
    let empty = CLIENT_PKG.replace("entry = \"dist/client.js\"", "entry = \"\"");
    assert!(refused(&empty).contains("entry"), "{}", refused(&empty));
    let bad = CLIENT_PKG.replace("id    = \"acme\"", "id    = \"Acme UI\"");
    assert!(refused(&bad).contains("Acme UI"), "{}", refused(&bad));
}

#[test]
fn an_element_needs_a_fallback_and_a_fixture() {
    let no_fallback = CLIENT_PKG.replace("fallback = \"card\"\n", "");
    // A missing key is a syntax error from the parser; either way it names the key.
    assert!(
        refused(&no_fallback).contains("fallback"),
        "{}",
        refused(&no_fallback)
    );
    let empty = CLIENT_PKG.replace("fixture  = \"fixtures/card.json\"", "fixture = \"\"");
    assert!(refused(&empty).contains("fixture"), "{}", refused(&empty));
}

#[test]
fn a_package_of_clients_alone_has_no_guest_to_load() {
    let m = ExtensionManifest::from_toml_str(CLIENT_PKG, "acme-ui/orrery.toml").unwrap();
    assert!(m.is_client_only());
    let with_tool = CLIENT_PKG.replace(
        "[[provides.clients]]",
        "[provides]\ntools = [\"x\"]\n\n[[provides.clients]]",
    );
    let m = ExtensionManifest::from_toml_str(&with_tool, "acme-ui/orrery.toml").unwrap();
    assert!(!m.is_client_only());
}

#[test]
fn a_client_may_ship_fixtures_and_an_empty_path_is_refused() {
    let with = CLIENT_PKG.replace(
        "entry = \"dist/client.js\"",
        "entry = \"dist/client.js\"
fixtures = \"fixtures\"",
    );
    let m = ExtensionManifest::from_toml_str(&with, "acme-ui/orrery.toml").expect("parses");
    assert_eq!(m.provides.clients[0].fixtures.as_deref(), Some("fixtures"));
    let empty = CLIENT_PKG.replace(
        "entry = \"dist/client.js\"",
        "entry = \"dist/client.js\"
fixtures = \"\"",
    );
    let why = refused(&empty);
    assert!(
        why.contains("fixtures") && why.contains("directory"),
        "{why}"
    );
}

/// `[listing]` (decision 0065): optional, gallery-only, and checked so a card
/// never links somewhere it should not.
#[test]
fn listing_is_optional_and_checked() {
    let plain = ExtensionManifest::from_toml_str(CANONICAL, "orrery.toml").expect("no listing");
    assert_eq!(plain.listing, orrery_ext_api::ExtensionListing::default());

    let with = format!(
        "{CANONICAL}\n[listing]\nimage = \"docs/card.png\"\nhomepage = \"https://example.dev/bg\"\n"
    );
    let parsed = ExtensionManifest::from_toml_str(&with, "orrery.toml").expect("a listing");
    assert_eq!(parsed.listing.image.as_deref(), Some("docs/card.png"));
    assert_eq!(
        parsed.listing.homepage.as_deref(),
        Some("https://example.dev/bg")
    );

    for (table, needle) in [
        ("homepage = \"http://example.dev\"", "https://"),
        ("image = \"../outside.png\"", "inside the package"),
        ("image = \"C:/card.png\"", "inside the package"),
        ("colour = \"red\"", "colour"),
    ] {
        let src = format!("{CANONICAL}\n[listing]\n{table}\n");
        let err = ExtensionManifest::from_toml_str(&src, "orrery.toml")
            .expect_err("a bad [listing] is refused");
        assert!(err.to_string().contains(needle), "{table}: {err}");
    }
}

/// Plan 41 W1.2: `[[provides.placements]]` (decision 0088 §5).
#[test]
fn placements_parse_and_inline_or_hidden_is_refused() {
    let with = |placement: &str| {
        format!(
            "{CANONICAL}\n[[provides.placements]]\nid = \"todo\"\nplacement = \"{placement}\"\ntitle = \"Todo\"\n"
        )
    };
    let m = ExtensionManifest::from_toml_str(&with("pane.right"), "x/orrery.toml").unwrap();
    assert_eq!(m.provides.placements.len(), 1);
    assert_eq!(
        m.provides.placements[0].placement,
        orrery_proto::Placement::PaneRight
    );
    assert_eq!(m.provides.placements[0].title, "Todo");

    for bad in ["inline", "hidden"] {
        let err = ExtensionManifest::from_toml_str(&with(bad), "x/orrery.toml").unwrap_err();
        assert!(
            err.to_string()
                .contains("band, pane.left, pane.right or footer"),
            "{err}"
        );
    }

    let twice = format!(
        "{}[[provides.placements]]\nid = \"todo\"\nplacement = \"band\"\ntitle = \"T\"\n",
        with("band")
    );
    let err = ExtensionManifest::from_toml_str(&twice, "x/orrery.toml").unwrap_err();
    assert!(err.to_string().contains("twice"), "{err}");

    let untitled =
        format!("{CANONICAL}\n[[provides.placements]]\nid = \"todo\"\nplacement = \"band\"\n");
    assert!(
        ExtensionManifest::from_toml_str(&untitled, "x/orrery.toml").is_err(),
        "title is required"
    );
}

/// Decision 0089: `[extension] resident`, false unless written.
#[test]
fn resident_defaults_to_false() {
    assert!(
        !ExtensionManifest::from_toml_str(CANONICAL, "x/orrery.toml")
            .unwrap()
            .resident
    );
    let src = CANONICAL.replace(
        "runtime = \"native\"",
        "runtime = \"native\"\nresident = true",
    );
    assert!(
        ExtensionManifest::from_toml_str(&src, "x/orrery.toml")
            .unwrap()
            .resident
    );
}

/// Decision 0085: `renderers` still parses, and says it does nothing.
#[test]
fn renderers_parse_with_a_note() {
    assert!(
        ExtensionManifest::from_toml_str(CANONICAL, "x/orrery.toml")
            .unwrap()
            .notes()
            .is_empty()
    );
    let src = CANONICAL.replace(
        "tools = [\"impacted\", \"deps\"]",
        "tools = [\"impacted\"]\nrenderers = [\"chart\"]",
    );
    let m = ExtensionManifest::from_toml_str(&src, "x/orrery.toml").unwrap();
    assert_eq!(m.provides.renderers, ["chart"]);
    let notes = m.notes();
    assert_eq!(notes.len(), 1);
    assert!(notes[0].starts_with("renderers is unused"), "{}", notes[0]);
}

/// Decision 0092 §3: a declared extension, with no process.
const DECLARED: &str = r#"
[extension]
api     = "orrery-ext/1"
name    = "ci-board"
version = "0.1.0"
runtime = "none"

[requires]
read = ["$WORKSPACE/.ci/**"]

[[provides.components]]
name      = "runs"
summary   = "The last CI runs"
structure = { type = "table", columns = ["run", "status"], rows = { "$data" = "/runs" } }
schema    = { type = "object" }

[[provides.components]]
name    = "cost"
summary = "What this session cost"
file    = "cost.json"

[[provides.placements]]
id        = "ci"
placement = "pane.right"
title     = "CI"
component = "runs"
data      = { file = ".ci/runs.json" }

[[provides.placements]]
id        = "spend"
placement = "footer"
title     = "Cost"
component = "cost"
data      = "$cost"

[provides.actions.rerun]
command = "/ci rerun"

[provides.actions.explain]
send = "Explain the failing run"
"#;

fn declared_err(src: &str) -> String {
    ExtensionManifest::from_toml_str(src, "ci-board/orrery.toml")
        .expect_err("refused")
        .to_string()
}

#[test]
fn a_declared_extension_parses_with_components_placements_and_actions() {
    use orrery_ext_api::manifest::DataSource;
    let m = ExtensionManifest::from_toml_str(DECLARED, "ci-board/orrery.toml").unwrap();
    assert_eq!(m.runtime, RuntimeKind::Declared);
    assert_eq!(m.runtime.to_string(), "none");
    assert_eq!(m.provides.components.len(), 2);
    assert_eq!(
        m.provides.components[0].structure.as_ref().unwrap()["type"],
        "table"
    );
    assert_eq!(
        m.provides.placements[0].data,
        Some(DataSource::File {
            file: ".ci/runs.json".into()
        })
    );
    assert_eq!(
        m.provides.placements[1].data,
        Some(DataSource::Host("$cost".into()))
    );
    assert_eq!(
        m.provides.actions["rerun"].command.as_deref(),
        Some("/ci rerun")
    );
    assert_eq!(
        m.provides.actions["explain"].send.as_deref(),
        Some("Explain the failing run")
    );
    assert!(!m.provides.is_empty());
}

#[test]
fn a_declared_extension_refuses_what_needs_code() {
    let tools = DECLARED.replacen(
        "runtime = \"none\"\n",
        "runtime = \"none\"\n\n[provides]\ntools = [\"x\"]\n",
        1,
    );
    let err = declared_err(&tools);
    assert!(err.contains("need code") && err.contains("x"), "{err}");
    let process = DECLARED.replacen(
        "[requires]",
        "[process]\ncommand = \"./x\"\n\n[requires]",
        1,
    );
    assert!(declared_err(&process).contains("starts no process"));
}

#[test]
fn a_placement_naming_an_unknown_component_is_refused_with_the_fix() {
    let err = declared_err(&DECLARED.replacen("component = \"runs\"", "component = \"nope\"", 1));
    assert!(
        err.contains("`nope`") && err.contains("[[provides.components]]"),
        "{err}"
    );
}

#[test]
fn data_without_a_component_or_from_an_unknown_host_value_is_refused() {
    let no_comp = DECLARED.replacen("component = \"runs\"\n", "", 1);
    assert!(declared_err(&no_comp).contains("no `component`"));
    let host = DECLARED.replacen("\"$cost\"", "\"$weather\"", 1);
    let err = declared_err(&host);
    assert!(
        err.contains("$weather") && err.contains("$session"),
        "{err}"
    );
}

#[test]
fn an_action_needs_exactly_one_of_send_or_command() {
    let both = DECLARED.replacen(
        "command = \"/ci rerun\"",
        "command = \"/ci rerun\"\nsend = \"hi\"",
        1,
    );
    assert!(declared_err(&both).contains("exactly one"));
    let neither = format!("{DECLARED}\n[provides.actions.empty]\n");
    assert!(declared_err(&neither).contains("exactly one"));
    let slashless = DECLARED.replacen("\"/ci rerun\"", "\"ci rerun\"", 1);
    assert!(declared_err(&slashless).contains("starts with `/`"));
}

#[test]
fn a_component_needs_one_structure_source_and_a_unique_name() {
    let both = DECLARED.replacen(
        "file    = \"cost.json\"",
        "file = \"cost.json\"\nstructure = { type = \"text\" }",
        1,
    );
    assert!(declared_err(&both).contains("exactly one of `structure`"));
    let dup = DECLARED.replacen("name    = \"cost\"", "name    = \"runs\"", 1);
    assert!(declared_err(&dup).contains("twice"));
}

#[test]
fn a_file_data_source_needs_a_read_grant_over_it() {
    let none = DECLARED.replacen("[requires]\nread = [\"$WORKSPACE/.ci/**\"]\n", "", 1);
    let err = declared_err(&none);
    assert!(
        err.contains("`[requires] read`") && err.contains(".ci/runs.json"),
        "{err}"
    );
    let elsewhere = DECLARED.replacen("$WORKSPACE/.ci/**", "$WORKSPACE/docs/**", 1);
    assert!(declared_err(&elsewhere).contains("does not cover"));
}

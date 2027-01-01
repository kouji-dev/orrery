//! The manifest is the contract. Everything here is a rule a third-party
//! extension will be held to, so every one of them is asserted rather than
//! documented.

use orrery_ext_api::manifest::{
    AskFormat, ExtensionManifest, Kinds, ManifestError, Requirement, RuntimeKind, ViewLang,
    ViewPlace,
};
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
    let src = CANONICAL.replace("orrery-ext/1", "orrery-ext/3");
    let err = ExtensionManifest::from_toml_str(&src, "buildgraph/orrery.toml")
        .expect_err("an api major this build does not know must not load");

    assert!(
        matches!(err, ManifestError::UnknownApi { found: 3, .. }),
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
fn an_unknown_provides_field_warns_and_names_the_known_keys() {
    // decision 0104 §10: within one api, an unknown field warns and is ignored.
    let src = CANONICAL.replace("tools = [\"impacted\", \"deps\"]", "toolz = [\"impacted\"]");
    let m = ExtensionManifest::from_toml_str(&src, "typo/orrery.toml").expect("warns, loads");
    assert!(m.provides.tools.is_empty());
    let w = m.warnings.join(
        "
",
    );
    assert!(w.contains("provides.toolz") && w.contains("`tools`"), "{w}");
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
    ] {
        let src = format!("{CANONICAL}\n[listing]\n{table}\n");
        let err = ExtensionManifest::from_toml_str(&src, "orrery.toml")
            .expect_err("a bad [listing] is refused");
        assert!(err.to_string().contains(needle), "{table}: {err}");
    }
    // An unknown [listing] key warns (0104 §10).
    let src = format!(
        "{CANONICAL}
[listing]
colour = \"red\"
"
    );
    let m = ExtensionManifest::from_toml_str(&src, "orrery.toml").expect("warns, loads");
    assert!(m.warnings.iter().any(|w| w.contains("listing.colour")));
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

/// Decision 0124: a declared extension, with no process: its mods are
/// `[surface.<id>] path` lines, everything else in the JSON files.
const DECLARED: &str = r#"
[extension]
api     = "orrery-ext/2"
name    = "ci-board"
version = "0.1.0"
runtime = "none"

[requires]
read = ["$WORKSPACE/.ci/**"]

[[provides.placements]]
id        = "ci"
placement = "pane.right"
title     = "CI"

[surface.board]
path = "./board.json"

[surface.exit-code]
path = "exit_code.json"
"#;

fn declared_err(src: &str) -> String {
    ExtensionManifest::from_toml_str(src, "ci-board/orrery.toml")
        .expect_err("refused")
        .to_string()
}

#[test]
fn a_declared_extension_parses_with_its_surfaces() {
    let m = ExtensionManifest::from_toml_str(DECLARED, "ci-board/orrery.toml").unwrap();
    assert_eq!(m.runtime, RuntimeKind::Declared);
    assert_eq!(m.runtime.to_string(), "none");
    assert_eq!(m.api.major, 2);
    assert_eq!(m.surfaces["board"].path, "./board.json");
    assert_eq!(m.surfaces["exit-code"].path, "exit_code.json");
    assert_eq!(m.provides.placements[0].id, "ci");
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
fn a_surface_path_stays_in_the_package_and_is_json() {
    for bad in ["../x.json", "/etc/x.json", "C:/x.json", "board.toml", ""] {
        let src = DECLARED.replacen("\"./board.json\"", &format!("\"{bad}\""), 1);
        let err = declared_err(&src);
        assert!(
            err.contains("[surface.board]") && err.contains("inside the package"),
            "{bad}: {err}"
        );
    }
    let id = DECLARED.replacen("[surface.board]", "[surface.Board_1]", 1);
    assert!(declared_err(&id).contains("lowercase"));
}

/// Decision 0142: a view is `[surface.<id>] entry`, a `.jsx`/`.tsx` module.
const VIEW: &str = r#"
[extension]
api     = "orrery-ext/2"
name    = "changes"
version = "0.1.0"
runtime = "none"

[surface.panel]
entry = "views/panel.tsx"
place = "pane.right"
title = "Changes"

[surface.board]
entry = "./board.jsx"
"#;

#[test]
fn a_view_parses_apart_from_json_surfaces() {
    let m = ExtensionManifest::from_toml_str(VIEW, "changes/orrery.toml").unwrap();
    assert!(m.surfaces.is_empty(), "a view is not a JSON surface");
    let panel = &m.views["panel"];
    assert_eq!(panel.entry, "views/panel.tsx");
    assert_eq!(panel.place, ViewPlace::PaneRight);
    assert_eq!(panel.title.as_deref(), Some("Changes"));
    assert_eq!(m.views["board"].place, ViewPlace::PaneRight, "the default");
    for p in ViewPlace::ALL {
        let src = VIEW.replacen("\"pane.right\"", &format!("\"{p}\""), 1);
        let m = ExtensionManifest::from_toml_str(&src, "changes/orrery.toml").unwrap();
        assert_eq!(m.views["panel"].place.as_str(), *p);
    }
    for (spelling, place) in [("footer", ViewPlace::Footer), ("popup", ViewPlace::Popup)] {
        let src = VIEW.replacen("\"pane.right\"", &format!("\"{spelling}\""), 1);
        let m = ExtensionManifest::from_toml_str(&src, "changes/orrery.toml").unwrap();
        assert_eq!(m.views["panel"].place, place, "{spelling}");
    }
}

#[test]
fn a_view_says_which_sessions_it_shows_on() {
    use orrery_ext_api::manifest::ViewShows;
    let m = ExtensionManifest::from_toml_str(VIEW, "changes/orrery.toml").unwrap();
    assert_eq!(m.views["panel"].shows, ViewShows::Always, "the default");
    for w in ViewShows::ALL {
        let src = VIEW.replacen(
            "title = \"Changes\"",
            &format!("title = \"Changes\"\nshows = \"{w}\""),
            1,
        );
        let m = ExtensionManifest::from_toml_str(&src, "changes/orrery.toml").unwrap();
        assert_eq!(m.views["panel"].shows.as_str(), *w);
    }
    let wrong = VIEW.replacen(
        "title = \"Changes\"",
        "title = \"Changes\"\nshows = \"git\"",
        1,
    );
    let err = declared_err(&wrong);
    assert!(
        err.contains("shows = \"git\"") && err.contains("always, repository, agent"),
        "{err}"
    );
}

#[test]
fn a_surface_takes_exactly_one_of_path_and_entry() {
    let both = VIEW.replacen(
        "entry = \"./board.jsx\"",
        "entry = \"./board.jsx\"\npath = \"./board.json\"",
        1,
    );
    let err = declared_err(&both);
    assert!(
        err.contains("both `path` and `entry`") && err.contains("[surface.board]"),
        "{err}"
    );
    let neither = VIEW.replacen("entry = \"./board.jsx\"", "", 1);
    let err = declared_err(&neither);
    assert!(
        err.contains("needs `path") && err.contains("entry = \"views/board.tsx\""),
        "{err}"
    );
}

#[test]
fn a_view_refuses_a_bad_entry_place_or_api() {
    for bad in [
        "../x.tsx",
        "/x.tsx",
        "C:/x.tsx",
        "views/panel.ts",
        "views/panel.json",
    ] {
        let src = VIEW.replacen("\"views/panel.tsx\"", &format!("\"{bad}\""), 1);
        let err = declared_err(&src);
        assert!(
            err.contains(".jsx, .tsx or .wasm file inside the package"),
            "{bad}: {err}"
        );
    }
    let place = VIEW.replacen("\"pane.right\"", "\"left\"", 1);
    let err = declared_err(&place);
    assert!(
        err.contains("not a place")
            && err.contains("pane.left, pane.right, below, tab, footer, popup"),
        "{err}"
    );
    let near = VIEW.replacen("\"pane.right\"", "\"footbar\"", 1);
    let err = declared_err(&near);
    assert!(
        err.contains("not a place") && err.contains("footer, popup"),
        "{err}"
    );
    let v1 = VIEW.replacen("orrery-ext/2", "orrery-ext/1", 1);
    assert!(declared_err(&v1).contains("needs `api = \"orrery-ext/2\"`"));
    let title = VIEW.replacen("\"Changes\"", "\" \"", 1);
    assert!(declared_err(&title).contains("title` is empty"));
}

/// Decision 0157: a `.wasm` entry is a view too; `rust` names the crate that builds it.
#[test]
fn a_wasm_view_names_its_crate() {
    let src = VIEW.replacen(
        "entry = \"views/panel.tsx\"",
        "entry = \"views/panel.wasm\"
rust = \"views/panel\"",
        1,
    );
    let m = ExtensionManifest::from_toml_str(&src, "changes/orrery.toml").unwrap();
    let panel = &m.views["panel"];
    assert_eq!(panel.lang(), ViewLang::Wasm);
    assert_eq!(
        panel.rust.as_deref(),
        Some(std::path::Path::new("views/panel"))
    );
    assert_eq!(m.views["board"].lang(), ViewLang::Jsx);
    assert_eq!(m.views["board"].rust, None);
    // A crate at the package's root, and a prebuilt `.wasm` with no crate.
    let root = src.replacen("\"views/panel\"", "\".\"", 1);
    assert!(ExtensionManifest::from_toml_str(&root, "x/orrery.toml").is_ok());
    let prebuilt = src.replacen("rust = \"views/panel\"", "", 1);
    let m = ExtensionManifest::from_toml_str(&prebuilt, "x/orrery.toml").unwrap();
    assert_eq!(m.views["panel"].lang(), ViewLang::Wasm);
}

#[test]
fn a_rust_crate_needs_a_wasm_entry_inside_the_package() {
    let jsx = VIEW.replacen(
        "entry = \"./board.jsx\"",
        "entry = \"./board.jsx\"
rust = \"views/board\"",
        1,
    );
    let err = declared_err(&jsx);
    assert!(
        err.contains("[surface.board] rust") && err.contains("entry = \"views/board.wasm\""),
        "{err}"
    );
    for bad in ["../panel", "/abs", "C:/x"] {
        let src = VIEW.replacen(
            "entry = \"views/panel.tsx\"",
            &format!(
                "entry = \"views/panel.wasm\"
rust = \"{bad}\""
            ),
            1,
        );
        let err = declared_err(&src);
        assert!(
            err.contains("the crate is a folder inside the package"),
            "{bad}: {err}"
        );
    }
}

/// 0124 unchanged: `place` and `title` of a JSON surface live in its file.
#[test]
fn a_json_surface_refuses_place_and_title() {
    let src = DECLARED.replacen(
        "path = \"./board.json\"",
        "path = \"./board.json\"\nplace = \"tab\"",
        1,
    );
    let err = declared_err(&src);
    assert!(err.contains("sets `place` beside `path`"), "{err}");
    let src = DECLARED.replacen(
        "path = \"./board.json\"",
        "path = \"./board.json\"\ntitle = \"B\"",
        1,
    );
    assert!(declared_err(&src).contains("sets `title` beside `path`"));
}

/// Decision 0148: a launcher is data; decision 0144: it is Workspace.
const LAUNCHER: &str = r#"
[extension]
api     = "orrery-ext/2"
name    = "claude-code"
version = "0.1.0"
runtime = "none"

[[provides.launchers]]
id      = "claude"
title   = "Claude Code"
command = "claude"
args    = []
detect  = ["claude", "--version"]
install = "https://docs.claude.com/en/docs/claude-code/setup"

[requires]
spawn = ["claude"]
"#;

#[test]
fn a_launcher_parses_and_is_workspace() {
    let m = ExtensionManifest::from_toml_str(LAUNCHER, "claude-code/orrery.toml").unwrap();
    let l = &m.launchers()[0];
    assert_eq!(
        (l.id.as_str(), l.title.as_str(), l.command.as_str()),
        ("claude", "Claude Code", "claude")
    );
    assert_eq!(l.detect, ["claude", "--version"]);
    assert!(l.args.is_empty());
    assert_eq!(
        m.kinds(),
        Kinds {
            workspace: true,
            agent: false
        }
    );
    assert_eq!(m.kinds().names(), ["workspace"]);
}

#[test]
fn a_launcher_refuses_what_cannot_run() {
    let err = |from: &str, to: &str| declared_err(&LAUNCHER.replacen(from, to, 1));
    assert!(
        err("id      = \"claude\"", "id = \"Claude Code\"")
            .contains("launcher id `Claude Code` is not usable")
    );
    assert!(err("command = \"claude\"", "command = \"\"").contains("needs a `title`"));
    assert!(err("https://docs", "http://docs").contains("not an https:// page"));
    assert!(err("[\"claude\", \"--version\"]", "[\"\"]").contains("empty program in `detect`"));
    let twice = format!(
        "{LAUNCHER}\n[[provides.launchers]]\nid = \"claude\"\ntitle = \"Again\"\ncommand = \"claude\"\n"
    );
    assert!(declared_err(&twice).contains("declared twice"));
    assert!(
        err("[requires]", "resume = [\"--resume\"]\n\n[requires]")
            .contains("`resume` without `{session}`")
    );
}

/// Decision 0159 §5: a launcher says how its CLI resumes a session.
#[test]
fn a_launcher_says_how_it_resumes() {
    let m = ExtensionManifest::from_toml_str(LAUNCHER, "claude-code/orrery.toml").unwrap();
    assert!(m.launchers()[0].resume.is_empty(), "unset: opens fresh");
    let with = LAUNCHER.replacen(
        "[requires]",
        "resume = [\"--resume\", \"{session}\"]\n\n[requires]",
        1,
    );
    let m = ExtensionManifest::from_toml_str(&with, "claude-code/orrery.toml").unwrap();
    assert_eq!(m.launchers()[0].resume, ["--resume", "{session}"]);
    let shipped = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../../extensions/crates/orrery-ext-provider-claude-code/orrery.toml");
    let m = ExtensionManifest::from_path(&shipped).unwrap();
    assert_eq!(m.launchers()[0].resume, ["--resume", "{session}"]);
}

/// Decision 0167: a launcher says how its CLI picks up its last conversation.
#[test]
fn a_launcher_says_how_it_continues() {
    let m = ExtensionManifest::from_toml_str(LAUNCHER, "claude-code/orrery.toml").unwrap();
    assert!(
        m.launchers()[0].continue_args.is_empty(),
        "unset: no Continue"
    );
    let with = LAUNCHER.replacen(
        "[requires]",
        "continue = [\"resume\", \"--last\"]\n\n[requires]",
        1,
    );
    let m = ExtensionManifest::from_toml_str(&with, "codex/orrery.toml").unwrap();
    assert_eq!(m.launchers()[0].continue_args, ["resume", "--last"]);
    let shipped = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../../extensions/crates/orrery-ext-provider-claude-code/orrery.toml");
    let m = ExtensionManifest::from_path(&shipped).unwrap();
    assert_eq!(m.launchers()[0].continue_args, ["--continue"]);
}

/// Decision 0205: a launcher names variables of its CLI, never the node's own.
#[test]
fn a_launcher_names_its_clis_variables() {
    let with = |line: &str| LAUNCHER.replacen("[requires]", &format!("{line}\n\n[requires]"), 1);
    let read = |line: &str| ExtensionManifest::from_toml_str(&with(line), "p/orrery.toml");
    let m = read(r#"env = { PI_PROGRAM_STATUS = "1" }"#).unwrap();
    assert_eq!(m.launchers()[0].env["PI_PROGRAM_STATUS"], "1");
    for line in [
        r#"env = { PATH = "x" }"#,
        r#"env = { Path = "x" }"#,
        r#"env = { ORRERY_HOME = "x" }"#,
        r#"env = { orrery_terminal = "x" }"#,
        r#"env = { "A=B" = "x" }"#,
        r#"env = { "" = "x" }"#,
        r#"env = { "1A" = "x" }"#,
        r#"env = { A = "a\u0000b" }"#,
    ] {
        let err = read(line).unwrap_err().to_string();
        assert!(
            err.contains("`env.") && err.contains("claude"),
            "{line}: {err}"
        );
    }
    let shipped = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../../extensions/launchers/pi/orrery.toml");
    let m = ExtensionManifest::from_path(&shipped).unwrap();
    assert_eq!(m.launchers()[0].env["PI_PROGRAM_STATUS"], "1");
}

fn account_of(account: &str) -> Result<ExtensionManifest, String> {
    ExtensionManifest::from_toml_str(
        &LAUNCHER.replacen("[requires]", &format!("{account}\n\n[requires]"), 1),
        "claude-code/orrery.toml",
    )
    .map_err(|e| e.to_string())
}

#[test]
fn a_launcher_says_which_variable_moves_its_folder() {
    let none = ExtensionManifest::from_toml_str(LAUNCHER, "claude-code/orrery.toml").unwrap();
    assert!(none.launchers()[0].account.is_none(), "unset: one account");
    let m = account_of(
        "[provides.accounts.claude]\nfolder = \"CLAUDE_CONFIG_DIR\"\nusual = \"~/.claude\"\nready = [\"auth\", \"status\"]\nsigned-out = \"Not logged in\"\nunset = [\"ANTHROPIC_API_KEY\"]",
    )
    .unwrap();
    let a = m.launchers()[0].account.as_ref().unwrap();
    assert_eq!(
        (a.folder.as_str(), a.usual.as_str()),
        ("CLAUDE_CONFIG_DIR", "~/.claude")
    );
    assert_eq!(a.ready, ["auth", "status"]);
    assert_eq!(a.unset, ["ANTHROPIC_API_KEY"]);
    let least =
        "[provides.accounts.claude]\nfolder = \"PI_CODING_AGENT_DIR\"\nusual = \"~/.pi/agent\"";
    assert!(
        account_of(least).unwrap().launchers()[0]
            .account
            .as_ref()
            .unwrap()
            .ready
            .is_empty()
    );
    for (usual, ready) in [
        ("", "[]"),
        ("~", "[]"),
        ("~/", "[]"),
        ("/home/me/.claude", "[]"),
        ("~/../.claude", "[]"),
        ("~/.claude", "[\"claude\", \"auth\"]"),
        ("~/.claude", "[\" \"]"),
        // Nothing would tell a failure from "signed out".
        ("~/.claude", "[\"status\"]"),
    ] {
        let why = account_of(&format!(
            "[provides.accounts.claude]\nfolder = \"CLAUDE_CONFIG_DIR\"\nusual = \"{usual}\"\nready = {ready}"
        ))
        .expect_err(usual);
        assert!(
            why.contains("account.usual") || why.contains("account.ready"),
            "{why}"
        );
    }
}

/// `unsets` dropped alone would let the shell's key pay under the other account's name.
#[test]
fn an_account_with_an_unknown_key_is_dropped_whole() {
    let m = account_of(
        "[provides.accounts.claude]\nfolder = \"CLAUDE_CONFIG_DIR\"\nusual = \"~/.claude\"\nunsets = [\"ANTHROPIC_API_KEY\"]",
    )
    .unwrap();
    assert!(m.launchers()[0].account.is_none());
    assert_eq!(m.warnings.len(), 1, "{:?}", m.warnings);
    assert!(
        m.warnings[0].contains("[provides.accounts.claude]") && m.warnings[0].contains("unsets"),
        "{:?}",
        m.warnings
    );
}

#[test]
fn an_account_of_no_launcher_is_refused() {
    let why =
        account_of("[provides.accounts.codex]\nfolder = \"CODEX_HOME\"\nusual = \"~/.codex\"")
            .unwrap_err();
    assert!(why.contains("[provides.accounts.codex]"), "{why}");
}

/// Two keys of a newer Orrery in one table: each is dropped and said, and the launcher stays. Up to 0.6.1 the second one
/// refused the whole manifest.
#[test]
fn two_unknown_keys_of_a_launcher_warn() {
    let m = ExtensionManifest::from_toml_str(
        &LAUNCHER.replacen(
            "[requires]",
            "alpha = 1\n[provides.launchers.beta]\nid = \"x\"\nalpha = 2\n\n[requires]",
            1,
        ),
        "t",
    )
    .unwrap();
    assert_eq!(m.launchers()[0].id, "claude");
    assert_eq!(m.warnings.len(), 2, "{:?}", m.warnings);
    for key in ["launchers[0].alpha", "launchers[0].beta"] {
        assert!(
            m.warnings.iter().any(|w| w.contains(key)),
            "{key}: {:?}",
            m.warnings
        );
    }
}

/// What 0.6.1 reads of ours: one new key in a table at most, for it refuses the manifest over a second one.
#[test]
fn our_launchers_still_load_in_0_6_1() {
    let known = [
        "id", "title", "command", "args", "detect", "install", "state", "resume", "continue",
        "glyph", "color", "models", "model", "efforts", "effort", "answers", "env",
    ];
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../extensions");
    for rel in [
        "crates/orrery-ext-provider-claude-code",
        "launchers/codex",
        "launchers/pi",
        "launchers/copilot",
        "crates/orrery-ext-provider-gemini",
    ] {
        let text = std::fs::read_to_string(root.join(rel).join("orrery.toml")).unwrap();
        let table: toml::Table = toml::from_str(&text).unwrap();
        let launcher = table["provides"]["launchers"][0].as_table().unwrap();
        let new: Vec<_> = launcher
            .keys()
            .filter(|k| !known.contains(&k.as_str()))
            .collect();
        assert!(
            new.len() <= 1,
            "{rel}: {new:?}: move one beside the launcher, as `accounts` is"
        );
    }
}

#[test]
fn an_accounts_variable_is_never_path_or_orrerys() {
    let of = |folder: &str, unset: &str| {
        account_of(&format!(
            "[provides.accounts.claude]\nfolder = \"{folder}\"\nusual = \"~/.claude\"\nunset = [{unset}]"
        ))
    };
    for bad in [
        "PATH",
        "path",
        "HOME",
        "UserProfile",
        "NODE_OPTIONS",
        "LD_PRELOAD",
        "ORRERY_SESSION_PROOF",
        "orrery_session",
        "",
        "A=B",
        "1A",
    ] {
        let why = of(bad, "").expect_err(bad);
        assert!(why.contains("`account.folder"), "{bad}: {why}");
        let why = of("CLAUDE_CONFIG_DIR", &format!("\"{bad}\"")).expect_err(bad);
        assert!(why.contains("`account.unset"), "{bad}: {why}");
    }
    let many: Vec<String> = (0..65).map(|n| format!("\"A{n}\"")).collect();
    assert!(of("CLAUDE_CONFIG_DIR", &many[..64].join(", ")).is_ok());
    let why = of("CLAUDE_CONFIG_DIR", &many.join(", ")).unwrap_err();
    assert!(why.contains("at most 64"), "{why}");
}

#[test]
fn a_variable_is_not_both_set_and_taken_away() {
    for (env, unset, remove) in [
        ("ANTHROPIC_API_KEY", "ANTHROPIC_API_KEY", "from one of them"),
        ("anthropic_api_key", "ANTHROPIC_API_KEY", "from one of them"),
        ("CLAUDE_CONFIG_DIR", "A", "from `env`"),
        ("B", "CLAUDE_CONFIG_DIR", "from `unset`"),
    ] {
        let why = account_of(&format!(
            "env = {{ {env} = \"x\" }}\n[provides.accounts.claude]\nfolder = \"CLAUDE_CONFIG_DIR\"\nusual = \"~/.claude\"\nunset = [\"{unset}\"]"
        ))
        .expect_err(env);
        assert!(why.contains(remove), "{env} {unset}: {why}");
    }
}

#[test]
fn a_launcher_names_the_variable_of_its_key() {
    let of = |lines: &str| {
        account_of(&format!(
            "[provides.accounts.claude]\nfolder = \"ACME_HOME\"\nusual = \"~/.acme\"\n{lines}"
        ))
    };
    let m = of("key = \"ACME_KEY\"\nkey-example = \"$WORK_KEY\"").unwrap();
    let a = m.launchers()[0].account.as_ref().unwrap();
    assert_eq!(a.key.as_deref(), Some("ACME_KEY"));
    assert_eq!(a.key_example.as_deref(), Some("$WORK_KEY"));
    let m = of("key = \"ACME_KEY\"").unwrap();
    assert!(
        m.launchers()[0]
            .account
            .as_ref()
            .unwrap()
            .key_example
            .is_none()
    );
    let long = format!("key = \"ACME_KEY\"\nkey-example = \"{}\"", "x".repeat(81));
    for (lines, says) in [
        ("key = \"PATH\"", "`account.key = \"PATH\"`: name a variable"),
        ("key = \"ORRERY_SESSION\"", "never `PATH`"),
        ("key = \"acme_home\"", "write the variable its CLI reads"),
        (
            "key = \"ACME_KEY\"\nunset = [\"ACME_KEY\"]",
            "remove it from `unset`",
        ),
        ("key-example = \"$WORK_KEY\"", "add `key`"),
        ("key = \"ACME_KEY\"\nkey-example = \"\"", "shorten it"),
        ("key = \"ACME_KEY\"\nkey-example = \"a\\nb\"", "shorten it"),
        (long.as_str(), "shorten it"),
    ] {
        let why = of(lines).expect_err(lines);
        assert!(why.contains(says), "{lines}: {why}");
    }
    let why = account_of(
        "env = { ACME_KEY = \"x\" }\n[provides.accounts.claude]\nfolder = \"ACME_HOME\"\nusual = \"~/.acme\"\nkey = \"ACME_KEY\"",
    )
    .unwrap_err();
    assert!(why.contains("remove it from `env`"), "{why}");
}

#[test]
fn our_launchers_that_have_accounts() {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../extensions");
    for (rel, folder, usual, ready, unset, key) in [
        (
            "crates/orrery-ext-provider-claude-code",
            "CLAUDE_CONFIG_DIR",
            "~/.claude",
            &["auth", "status"][..],
            "ANTHROPIC_API_KEY",
            None,
        ),
        (
            "launchers/codex",
            "CODEX_HOME",
            "~/.codex",
            &["login", "status"][..],
            "CODEX_ACCESS_TOKEN",
            None,
        ),
        (
            "launchers/pi",
            "PI_CODING_AGENT_DIR",
            "~/.pi/agent",
            &[][..],
            "OPENAI_API_KEY",
            None,
        ),
        (
            "launchers/copilot",
            "COPILOT_HOME",
            "~/.copilot",
            &[][..],
            "COPILOT_PROVIDER_BASE_URL",
            Some("COPILOT_GITHUB_TOKEN"),
        ),
        (
            "crates/orrery-ext-provider-gemini",
            "GEMINI_CLI_HOME",
            "~/.gemini",
            &[][..],
            "GOOGLE_API_KEY",
            Some("GEMINI_API_KEY"),
        ),
    ] {
        let m = ExtensionManifest::from_path(root.join(rel).join("orrery.toml")).unwrap();
        let a = m.launchers()[0].account.as_ref().expect(rel);
        assert_eq!((a.folder.as_str(), a.usual.as_str()), (folder, usual));
        assert_eq!(a.ready, ready, "{rel}");
        assert_eq!(a.signed_out.is_empty(), ready.is_empty(), "{rel}");
        assert!(a.unset.iter().any(|n| n == unset), "{rel}");
        assert_eq!(a.key.as_deref(), key, "{rel}");
        assert_eq!(a.key_example.is_some(), key.is_some(), "{rel}");
        assert!(!a.unset.iter().any(|n| n == "GH_TOKEN"), "{rel}");
        let mut once = a.unset.clone();
        once.sort();
        once.dedup();
        assert_eq!(once.len(), a.unset.len(), "{rel}: each name once");
    }
}

/// A question to `claude` (decision 0213), with the launcher's lists it needs.
const ASK: &str = r#"
models  = ["opus", "haiku"]
model   = ["--model", "{model}"]
efforts = ["low", "high"]
effort  = ["--effort", "{effort}"]

[provides.launchers.ask]
args     = ["-p", "--tools", ""]
system   = ["--system-prompt", "{system}"]
format   = "json"
text     = "/result"
error    = "/is_error"
usage    = { input = "/usage/input_tokens", cost = "/total_cost_usd" }
ready    = ["auth", "status"]
sends-to = "Anthropic"
env      = { CLAUDE_CODE_MAX_RETRIES = "0" }
tiers    = { simple = { model = "haiku", effort = "low" } }

[requires]"#;

fn ask_of(ask: &str) -> Result<ExtensionManifest, String> {
    ExtensionManifest::from_toml_str(
        &LAUNCHER.replacen("[requires]", ask, 1),
        "claude-code/orrery.toml",
    )
    .map_err(|e| e.to_string())
}

fn ask_refused(from: &str, to: &str) -> String {
    assert!(ASK.contains(from), "{from}");
    ask_of(&ASK.replacen(from, to, 1)).expect_err(to)
}

#[test]
fn a_launchers_ask_reads() {
    let none = ExtensionManifest::from_toml_str(LAUNCHER, "claude-code/orrery.toml").unwrap();
    assert!(none.launchers()[0].ask.is_none(), "unset: never asked");
    let m = ask_of(ASK).unwrap();
    assert!(m.warnings.is_empty(), "{:?}", m.warnings);
    let a = m.launchers()[0].ask.as_ref().unwrap();
    assert_eq!(a.args, ["-p", "--tools", ""]);
    assert_eq!(a.format, AskFormat::Json);
    assert_eq!(a.text.as_deref(), Some("/result"));
    assert_eq!(a.usage.cost.as_deref(), Some("/total_cost_usd"));
    assert_eq!(a.usage.output, None);
    assert_eq!(a.ready, ["auth", "status"]);
    assert_eq!(a.sends_to, "Anthropic");
    assert_eq!(a.tiers.simple.model.as_deref(), Some("haiku"));
    assert_eq!(a.tiers.intelligent.model, None);
    // Text alone: no pointer, no `ready`.
    let text = "[provides.launchers.ask]\nargs = [\"-p\"]\nsends-to = \"Acme\"\n\n[requires]";
    let m = ask_of(text).unwrap();
    assert_eq!(
        m.launchers()[0].ask.as_ref().unwrap().format,
        AskFormat::Text
    );
}

#[test]
fn an_ask_without_args_is_refused_with_the_fix() {
    let e = ask_refused("args     = [\"-p\", \"--tools\", \"\"]", "");
    assert!(
        e.contains("`ask` without `args`") && e.contains("args = ["),
        "{e}"
    );
}

#[test]
fn an_ask_pointer_that_is_no_pointer_is_refused() {
    for bad in ["result", "", "/a~2b", "/a~"] {
        let e = ask_refused("\"/result\"", &format!("\"{bad}\""));
        assert!(
            e.contains("`ask.text") && e.contains("no JSON pointer"),
            "{e}"
        );
    }
    ask_of(&ASK.replacen("\"/result\"", "\"/a~1b/0/~0\"", 1)).unwrap();
    let e = ask_refused("cost = \"/total_cost_usd\"", "cost = \"total\"");
    assert!(e.contains("ask.usage.cost"), "{e}");
}

#[test]
fn an_ask_tier_names_a_listed_model_and_effort() {
    let e = ask_refused("model = \"haiku\"", "model = \"gpt\"");
    assert!(
        e.contains("ask.tiers.simple.model = \"gpt\"") && e.contains("opus, haiku"),
        "{e}"
    );
    let e = ask_refused("effort = \"low\"", "effort = \"max\"");
    assert!(e.contains("low, high"), "{e}");
}

#[test]
fn an_ask_refuses_what_cannot_be_asked_and_says_what_to_write() {
    for (from, to, says) in [
        ("\"{system}\"", "\"x\"", "`ask.system` without `{system}`"),
        ("format   = \"json\"", "", "write `format = \"json\"`"),
        ("format   = \"json\"", "format = \"xml\"", "`json`"),
        ("text     = \"/result\"", "", "text = \"/result\""),
        ("error    = \"/is_error\"", "", "error = \"/is_error\""),
        ("[\"auth\"", "[\"claude\", \"auth\"", "the arguments alone"),
        ("[\"auth\"", "[\" \"", "the arguments alone"),
        ("sends-to = \"Anthropic\"", "", "needs `ask.sends-to`"),
        ("\"Anthropic\"", "\"A\"", "2 to 40 characters"),
        (
            "\"Anthropic\"",
            "\"Anthropic\\nand friends\"",
            "on one line",
        ),
        ("\"Anthropic\"", "\"Anthropic\\u202e\"", "on one line"),
        (
            "CLAUDE_CODE_MAX_RETRIES",
            "ORRERY_HOME",
            "`ask.env.ORRERY_HOME`",
        ),
    ] {
        let e = ask_refused(from, to);
        assert!(e.contains(says) && e.contains("claude"), "{to}: {e}");
    }
    let long = ask_refused("Anthropic", &"a".repeat(41));
    assert!(long.contains("2 to 40 characters"), "{long}");
}

/// A key of a newer Orrery is dropped with a warning (decision 0104 §10): the launcher still loads.
#[test]
fn an_unknown_key_of_an_ask_warns() {
    let m = ask_of(&ASK.replacen("ready ", "order = 3\nready ", 1)).unwrap();
    assert!(m.launchers()[0].ask.is_some());
    assert!(m.warnings[0].contains("ask.order"), "{:?}", m.warnings);
}

/// The launcher the desktop app's tests ask in place of a paid one.
#[test]
fn the_fixture_launcher_can_be_asked() {
    let m = ExtensionManifest::from_path(
        std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../../clients/app/tests/fixtures/asker/orrery.toml"),
    )
    .unwrap();
    assert!(m.warnings.is_empty(), "{:?}", m.warnings);
    assert_eq!(
        m.launchers()[0].ask.as_ref().unwrap().env["ASKER_MODE"],
        "ok"
    );
}

/// The shipped question has every variable of the provider's own route (decision 0114), so a text with a file's path in
/// it makes Claude Code read nothing, and its hooks tell the node the prompt and the answer.
#[test]
fn claude_codes_ask_keeps_decision_0114() {
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../../extensions/crates/orrery-ext-provider-claude-code");
    let m = ExtensionManifest::from_path(dir.join("orrery.toml")).unwrap();
    assert!(m.warnings.is_empty(), "{:?}", m.warnings);
    let l = &m.launchers()[0];
    let ask = l.ask.as_ref().unwrap();
    let launch = std::fs::read_to_string(dir.join("src/launch.rs")).unwrap();
    let set = launch.split("pub const ENV").nth(1).unwrap();
    let set = &set[..set.find("];").unwrap()];
    let pairs: Vec<Vec<&str>> = set
        .lines()
        .filter(|l| l.trim_start().starts_with("(\""))
        .map(|l| l.split('"').skip(1).step_by(2).collect())
        .collect();
    assert!(pairs.len() > 10, "{pairs:?}");
    for p in pairs {
        assert_eq!(ask.env.get(p[0]).map(String::as_str), Some(p[1]), "{p:?}");
    }
    assert_eq!(ask.env["CLAUDE_CODE_DISABLE_ATTACHMENTS"], "1");
    assert_eq!(ask.env["CLAUDE_CODE_MAX_RETRIES"], "0");
    let tools = ask.args.iter().position(|a| a == "--tools").unwrap();
    assert_eq!(ask.args[tools + 1], "", "no tool");
    let hooks: serde_json::Value = serde_json::from_str(&l.args[1]).unwrap();
    for (hook, state) in [("UserPromptSubmit", "working"), ("Stop", "done")] {
        assert_eq!(
            hooks["hooks"][hook][0]["hooks"][0]["command"],
            format!("orrery node notify --state {state} --stdin")
        );
    }
}

/// Decision 0173: a launcher names the keys that answer its CLI's permission prompt.
#[test]
fn a_launcher_names_the_keys_that_answer_a_permission() {
    let m = ExtensionManifest::from_toml_str(LAUNCHER, "claude-code/orrery.toml").unwrap();
    assert!(
        m.launchers()[0].answers.is_none(),
        "unset: answered in the conversation"
    );
    let with = |line: &str| LAUNCHER.replacen("[requires]", &format!("{line}\n\n[requires]"), 1);
    let m = ExtensionManifest::from_toml_str(
        &with(r#"answers = { permission = { allow = "1", deny = "\u001b" } }"#),
        "claude-code/orrery.toml",
    )
    .unwrap();
    let keys = m.launchers()[0]
        .answers
        .as_ref()
        .unwrap()
        .permission
        .as_ref()
        .unwrap();
    assert_eq!((keys.allow.as_str(), keys.deny.as_str()), ("1", "\u{1b}"));
    for (line, says) in [
        (
            r#"answers = { permission = { allow = "1" } }"#,
            "`answers.permission.deny` of 0 bytes",
        ),
        (
            r#"answers = { permission = { allow = "", deny = "n" } }"#,
            "`answers.permission.allow` of 0 bytes",
        ),
        (
            r#"answers = { permission = { allow = "12345678901234567", deny = "n" } }"#,
            "1 to 16 keys",
        ),
        ("answers = {}", "`answers` with nothing in it"),
        (
            r#"answers = { question = { allow = "1", deny = "2" } }"#,
            "permission",
        ),
    ] {
        let err =
            ExtensionManifest::from_toml_str(&with(line), "claude-code/orrery.toml").unwrap_err();
        assert!(err.to_string().contains(says), "{line}: {err}");
    }
    // Claude Code's launcher answers its permission dialog.
    let shipped = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../../extensions/crates/orrery-ext-provider-claude-code/orrery.toml");
    let m = ExtensionManifest::from_path(&shipped).unwrap();
    let l = &m.launchers()[0];
    let keys = l.answers.as_ref().unwrap().permission.as_ref().unwrap();
    assert_eq!((keys.allow.as_str(), keys.deny.as_str()), ("1", "\u{1b}"));
    assert!(
        l.args[1].contains("--ask permission --stdin"),
        "the permission hook says what it asks"
    );
}

/// Decision 0216: Allow and Deny are for the tools the shipped launcher lists, and its hook decides nothing.
#[test]
fn claude_code_lists_no_plan_and_no_question() {
    let shipped = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../../extensions/crates/orrery-ext-provider-claude-code/orrery.toml");
    let m = ExtensionManifest::from_path(&shipped).unwrap();
    let l = &m.launchers()[0];
    let settings: serde_json::Value = serde_json::from_str(&l.args[1]).unwrap();
    let asked = &settings["hooks"]["PermissionRequest"];
    assert_eq!(asked.as_array().unwrap().len(), 1);
    assert!(asked[0].get("matcher").is_none(), "every tool is named");
    let hook = &asked[0]["hooks"][0];
    assert_eq!(hook["async"], true, "the CLI never waits for it");
    let tools: Vec<&str> = hook["command"]
        .as_str()
        .unwrap()
        .strip_prefix("orrery node asking --tools ")
        .unwrap()
        .split(',')
        .collect();
    assert_eq!(
        tools,
        [
            "Bash",
            "PowerShell",
            "Edit",
            "Write",
            "NotebookEdit",
            "WebFetch"
        ]
    );
    for tool in ["ExitPlanMode", "AskUserQuestion"] {
        assert!(!tools.contains(&tool), "{tool}");
    }
    assert_eq!(
        settings["hooks"]["PostToolUse"][0]["hooks"][0]["command"],
        "orrery node notify --state working --stdin",
        "the node learns which tool finished"
    );
    for arg in &l.args {
        assert!(!arg.contains(['|', '&', '<', '>', '^']), "{arg}");
    }
}

/// `[settings]`: the keys an extension keeps in `[extensions.<id>]`, with their values.
#[test]
fn settings_name_each_key_and_its_values() {
    let m = ExtensionManifest::from_toml_str(LAUNCHER, "x/orrery.toml").unwrap();
    assert!(m.settings.is_empty(), "unset: none");
    let with = format!("{LAUNCHER}\n[settings]\nlist = [\"tree\", \"flat\"]\n");
    let m = ExtensionManifest::from_toml_str(&with, "x/orrery.toml").unwrap();
    assert_eq!(m.settings["list"], ["tree", "flat"]);
    assert!(
        m.warnings.is_empty(),
        "known, not ignored: {:?}",
        m.warnings
    );
    for (bad, why) in [
        ("list = \"tree\"", "is not a list"),
        ("list = []", "lists no value"),
        ("list = [\"\"]", "not a non-empty string"),
        ("list = [1]", "not a non-empty string"),
    ] {
        let e = declared_err(&format!("{LAUNCHER}\n[settings]\n{bad}\n"));
        assert!(
            e.contains(why) && e.contains("list = [\"tree\", \"flat\"]"),
            "{bad}: {e}"
        );
    }
    // The shipped Changes declares its list.
    let shipped = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../../extensions/views/changes/orrery.toml");
    let m = ExtensionManifest::from_path(&shipped).unwrap();
    assert_eq!(m.settings["list"], ["tree", "flat"]);
}

/// A launcher names its icon: one character and its brand's colour.
#[test]
fn a_launcher_names_its_glyph_and_its_colour() {
    let m = ExtensionManifest::from_toml_str(LAUNCHER, "claude-code/orrery.toml").unwrap();
    assert!(
        m.launchers()[0].glyph.is_none() && m.launchers()[0].color.is_none(),
        "both may be left out"
    );
    let with = |lines: &str| LAUNCHER.replacen("[requires]", &format!("{lines}\n\n[requires]"), 1);
    let m = ExtensionManifest::from_toml_str(
        &with("glyph = \"✻\"\ncolor = \"#d97757\""),
        "claude-code/orrery.toml",
    )
    .unwrap();
    assert_eq!(m.launchers()[0].glyph.as_deref(), Some("✻"));
    assert_eq!(m.launchers()[0].color.as_deref(), Some("#d97757"));
    for (lines, says) in [
        ("glyph = \"CC\"", "write one character"),
        ("glyph = \" \"", "write one character"),
        ("glyph = \"\"", "write one character"),
        ("color = \"orange\"", "write it as `#rrggbb`"),
        ("color = \"#d977\"", "write it as `#rrggbb`"),
    ] {
        let err =
            ExtensionManifest::from_toml_str(&with(lines), "claude-code/orrery.toml").unwrap_err();
        assert!(err.to_string().contains(says), "{lines}: {err}");
    }
    // Orrery's own launchers each name one.
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../extensions");
    for rel in [
        "crates/orrery-ext-provider-claude-code",
        "crates/orrery-ext-provider-gemini",
        "launchers/codex",
        "launchers/copilot",
        "launchers/cursor",
        "launchers/pi",
        "launchers/orrery",
    ] {
        let m = ExtensionManifest::from_path(root.join(rel).join("orrery.toml")).unwrap();
        assert!(m.launchers().iter().all(|l| l.glyph.is_some()), "{rel}");
    }
}

/// A launcher lists the models and efforts its CLI takes, and the arguments that pick one.
#[test]
fn a_launcher_lists_its_models_and_efforts() {
    let m = ExtensionManifest::from_toml_str(LAUNCHER, "claude-code/orrery.toml").unwrap();
    let l = &m.launchers()[0];
    assert!(
        l.models.is_empty() && l.model.is_empty() && l.efforts.is_empty() && l.effort.is_empty()
    );
    let with = |lines: &str| LAUNCHER.replacen("[requires]", &format!("{lines}\n\n[requires]"), 1);
    let ok = "models = [\"opus\", \"sonnet\"]\nmodel = [\"--model\", \"{model}\"]\nefforts = [\"low\", \"high\"]\neffort = [\"--config\", \"reasoning={effort}\"]";
    let m = ExtensionManifest::from_toml_str(&with(ok), "claude-code/orrery.toml").unwrap();
    let l = &m.launchers()[0];
    assert_eq!(l.models, ["opus", "sonnet"]);
    assert_eq!(l.model, ["--model", "{model}"]);
    assert_eq!(l.efforts, ["low", "high"]);
    assert_eq!(l.effort, ["--config", "reasoning={effort}"]);
    // Efforts alone are fine: a CLI whose models are not a fixed list.
    ExtensionManifest::from_toml_str(
        &with("efforts = [\"low\"]\neffort = [\"--effort\", \"{effort}\"]"),
        "x/orrery.toml",
    )
    .unwrap();
    let many = format!(
        "models = [{}]\nmodel = [\"--model\", \"{{model}}\"]",
        (0..41)
            .map(|i| format!("\"m{i}\""))
            .collect::<Vec<_>>()
            .join(", ")
    );
    for (lines, says) in [
        ("models = [\"opus\"]".to_owned(), "`models` without `model`"),
        (
            "model = [\"--model\", \"{model}\"]".to_owned(),
            "`model` without `models`",
        ),
        (
            "efforts = [\"low\"]".to_owned(),
            "`efforts` without `effort`",
        ),
        (
            "effort = [\"--effort\", \"{effort}\"]".to_owned(),
            "`effort` without `efforts`",
        ),
        (
            "models = [\"opus\"]\nmodel = [\"--model\"]".to_owned(),
            "`model` without `{model}`",
        ),
        (
            "efforts = [\"low\"]\neffort = [\"--effort\", \"{model}\"]".to_owned(),
            "`effort` without `{effort}`",
        ),
        (
            "models = [\"\"]\nmodel = [\"--model\", \"{model}\"]".to_owned(),
            "entry \"\"",
        ),
        (
            "models = [\"big one\"]\nmodel = [\"--model\", \"{model}\"]".to_owned(),
            "no spaces",
        ),
        (
            "models = [\"--yolo\"]\nmodel = [\"--model\", \"{model}\"]".to_owned(),
            "no leading `-`",
        ),
        (
            "efforts = [\"low\", \"low\"]\neffort = [\"--effort\", \"{effort}\"]".to_owned(),
            "twice in `efforts`",
        ),
        (many, "keep it to 40"),
    ] {
        let err =
            ExtensionManifest::from_toml_str(&with(&lines), "claude-code/orrery.toml").unwrap_err();
        assert!(err.to_string().contains(says), "{lines}: {err}");
    }
    // Orrery's own launchers load with theirs.
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../extensions");
    let claude = ExtensionManifest::from_path(
        root.join("crates/orrery-ext-provider-claude-code/orrery.toml"),
    )
    .unwrap();
    assert_eq!(claude.launchers()[0].effort, ["--effort", "{effort}"]);
    for rel in [
        "launchers/codex",
        "launchers/copilot",
        "launchers/cursor",
        "launchers/pi",
        "launchers/orrery",
        "crates/orrery-ext-provider-gemini",
    ] {
        ExtensionManifest::from_path(root.join(rel).join("orrery.toml")).unwrap();
    }
}

/// Decision 0151: a launcher says how its state is read; `calls` is no group.
#[test]
fn a_launcher_says_how_its_state_is_read() {
    use orrery_proto::terminal::StateRoute;
    let m = ExtensionManifest::from_toml_str(LAUNCHER, "claude-code/orrery.toml").unwrap();
    assert_eq!(
        m.launchers()[0].state,
        None,
        "unset: the app sends none, the node reads osc"
    );
    let hooks = LAUNCHER.replacen(
        "[requires]",
        "state = \"hooks\"

[requires]",
        1,
    );
    let m = ExtensionManifest::from_toml_str(&hooks, "claude-code/orrery.toml").unwrap();
    assert_eq!(m.launchers()[0].state, Some(StateRoute::Hooks));
    let bad = LAUNCHER.replacen(
        "[requires]",
        "state = \"magic\"

[requires]",
        1,
    );
    assert!(ExtensionManifest::from_toml_str(&bad, "claude-code/orrery.toml").is_err());
    let calls = LAUNCHER.replacen(
        "[requires]",
        "[provides]
calls = [\"x\"]

[requires]",
        1,
    );
    let m = ExtensionManifest::from_toml_str(&calls, "claude-code/orrery.toml").unwrap();
    assert_eq!(m.provides.calls, ["x"]);
    assert_eq!(m.kinds().names(), ["workspace"], "calls make no group");
    assert!(m.contributions().is_empty(), "and no ledger row");

    // The shipped Claude Code launcher: hooks, with settings that are JSON.
    let shipped = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../../extensions/crates/orrery-ext-provider-claude-code/orrery.toml");
    let m = ExtensionManifest::from_path(&shipped).unwrap();
    let l = &m.launchers()[0];
    assert_eq!(l.state, Some(StateRoute::Hooks));
    assert_eq!(l.args[0], "--settings");
    let settings: serde_json::Value = serde_json::from_str(&l.args[1]).expect("JSON");
    for event in ["UserPromptSubmit", "Notification", "Stop"] {
        assert!(settings["hooks"][event].is_array(), "{event}: {settings}");
    }
    assert!(
        !l.args[1].contains(['|', '&', '<', '>', '^']),
        "nothing cmd.exe would read"
    );
}

#[test]
fn kinds_follow_what_is_provided() {
    let v = ExtensionManifest::from_toml_str(VIEW, "changes/orrery.toml").unwrap();
    assert_eq!(
        v.kinds(),
        Kinds {
            workspace: true,
            agent: false
        }
    );
    // A JSON surface draws in Orrery's agent and, since decision 0155, in the desktop app: both groups.
    let j = ExtensionManifest::from_toml_str(DECLARED, "ci-board/orrery.toml").unwrap();
    assert_eq!(
        j.kinds(),
        Kinds {
            workspace: true,
            agent: true
        }
    );
    let both = VIEW.replacen(
        "runtime = \"none\"",
        "runtime = \"node\"\n\n[provides]\ntools = [\"diff\"]",
        1,
    );
    let b = ExtensionManifest::from_toml_str(&both, "changes/orrery.toml").unwrap();
    assert_eq!(b.kinds().names(), ["workspace", "agent"]);
    // A slash command drives Orrery's agent: never in neither group.
    let cmd = VIEW.replacen(
        "runtime = \"none\"",
        "runtime = \"node\"\n\n[provides]\ncommands = [\"review\"]",
        1,
    );
    let c = ExtensionManifest::from_toml_str(&cmd, "changes/orrery.toml").unwrap();
    assert!(c.kinds().agent, "a command is Orrery agent");
    assert!(Kinds::AGENT_SENTENCE.ends_with("Does nothing for the other agents in your tabs."));
    assert_eq!(Kinds::WORKSPACE_SENTENCE, "Works with every agent");
}

/// Decision 0122 §8: an `orrery-ext/1` manifest that uses what `orrery/1`
/// took is refused naming the key, what replaces it and the docs page; one
/// that uses none of it still loads.
#[test]
fn orrery_1_keys_are_refused_with_their_replacement() {
    let v1 = |extra: &str| {
        format!(
            "[extension]\napi = \"orrery-ext/1\"\nname = \"old\"\nversion = \"0.1.0\"\nruntime = \"none\"\n\n{extra}"
        )
    };
    let cases = [
        (
            "[[provides.components]]\nname = \"c\"\nsummary = \"s\"\nfile = \"c.json\"\n",
            "[[provides.components]]",
            "[surface.<id>]",
        ),
        (
            "[provides.actions.go]\nsend = \"hi\"\n",
            "[provides.actions]",
            "prompt.send",
        ),
        (
            "[[provides.placements]]\nid = \"ci\"\nplacement = \"band\"\ntitle = \"CI\"\ncomponent = \"c\"\n",
            "`component`",
            "place",
        ),
        (
            "[[provides.placements]]\nid = \"ci\"\nplacement = \"band\"\ntitle = \"CI\"\ndata = \"$cost\"\n",
            "`data`",
            "feed",
        ),
    ];
    for (extra, key, fix) in cases {
        let err = declared_err(&v1(extra));
        assert!(
            err.contains(key) && err.contains(fix) && err.contains("getorrery.dev/extend/mods"),
            "{key}: {err}"
        );
    }
    // Nothing removed: an `orrery-ext/1` manifest still loads.
    let ok = v1("[[provides.placements]]\nid = \"ci\"\nplacement = \"band\"\ntitle = \"CI\"\n");
    let m = ExtensionManifest::from_toml_str(&ok, "old/orrery.toml").unwrap();
    assert_eq!(m.api.major, 1);
    // A major past this build's is still refused, with the update as the fix.
    let three = ok.replace("orrery-ext/1", "orrery-ext/3");
    assert!(declared_err(&three).contains("update Orrery"));
}

// Decision 0104 §1, §4, §10: `[lang.*]`, `hidden`, and manifests that evolve.

const PROCESS: &str = r#"
[extension]
api     = "orrery-ext/1"
name    = "bg"
version = "0.1.0"
runtime = "process"

[process]
command = "./bg"
"#;

#[test]
fn an_unknown_top_level_key_warns_and_is_ignored() {
    let src = format!("future_table_key = 3\n{PROCESS}");
    let m = ExtensionManifest::from_toml_str(&src, "bg/orrery.toml").expect("warns, loads");
    assert_eq!(m.warnings.len(), 1, "{:?}", m.warnings);
    let w = &m.warnings[0];
    assert!(
        w.contains("`future_table_key`") && w.contains("`extension`"),
        "{w}"
    );
    assert!(m.notes().contains(w), "warnings surface through notes()");
}

#[test]
fn an_unknown_key_in_process_warns_and_names_the_known_keys() {
    let src = format!("{PROCESS}comand_typo = \"x\"\n");
    let m = ExtensionManifest::from_toml_str(&src, "bg/orrery.toml").expect("warns, loads");
    assert_eq!(m.process.unwrap().command, "./bg");
    let w = &m.warnings[0];
    assert!(
        w.contains("`process.comand_typo`") && w.contains("`command`"),
        "{w}"
    );
}

#[test]
fn unknown_keys_in_several_tables_each_warn() {
    let src = PROCESS.replacen(
        "runtime = \"process\"",
        "runtime = \"process\"\nsparkle = true",
        1,
    ) + "glitter = 1\n[requires]\nquantum = true\n";
    let m = ExtensionManifest::from_toml_str(&src, "bg/orrery.toml").expect("warns, loads");
    let all = m.warnings.join("\n");
    assert_eq!(m.warnings.len(), 3, "{all}");
    for key in ["extension.sparkle", "process.glitter", "requires.quantum"] {
        assert!(all.contains(key), "{key} in {all}");
    }
}

#[test]
fn a_wrong_value_still_fails() {
    let src = format!("{PROCESS}cache_offers = \"yes\"\n");
    let err = ExtensionManifest::from_toml_str(&src, "bg/orrery.toml").unwrap_err();
    assert!(matches!(err, ManifestError::Syntax { .. }), "{err:?}");
    let tcp = format!("{PROCESS}channel = \"tcp\"\n");
    ExtensionManifest::from_toml_str(&tcp, "bg/orrery.toml").expect_err("only pipe or stdio");
}

#[test]
fn a_newer_api_says_update_orrery_even_with_fields_this_build_cannot_read() {
    let src = PROCESS.replacen("orrery-ext/1", "orrery-ext/9", 1) + "[process.future]\nx = 1\n";
    let err = ExtensionManifest::from_toml_str(&src, "bg/orrery.toml").unwrap_err();
    assert!(
        matches!(err, ManifestError::UnknownApi { found: 9, .. }),
        "{err:?}"
    );
    let msg = err.to_string();
    assert!(
        msg.contains("needs an Orrery newer than") && msg.contains("update Orrery"),
        "{msg}"
    );
}

const LANGS: &str = r#"
[extension]
api     = "orrery-ext/1"
name    = "git"
version = "0.2.1"

[lang.node]
runtime = "node"
path    = "node"
entry   = "dist/index.js"
build   = "pnpm build"

[lang.rust]
runtime = "process"
command = "./git"
args    = ["--stdio"]
channel = "pipe"
"#;

#[test]
fn lang_tables_list_compiled_first_and_resolve_by_name() {
    let m = ExtensionManifest::from_toml_str(LANGS, "git/orrery.toml").unwrap();
    assert_eq!(m.languages(), ["rust", "node"]);
    // No top-level runtime: the default language's.
    assert_eq!(m.runtime, RuntimeKind::Process);
    assert_eq!(m.process.as_ref().unwrap().command, "./git");

    let (name, rust) = m.lang(None).unwrap().unwrap();
    assert_eq!(name, "rust");
    let process = rust.process.as_ref().unwrap();
    assert_eq!(process.args, ["--stdio"]);
    assert_eq!(process.channel, orrery_ext_api::manifest::Channel::Pipe);

    let (_, node) = m.lang(Some("node")).unwrap().unwrap();
    assert_eq!(node.runtime, RuntimeKind::Node);
    assert_eq!(node.entry.as_deref(), Some("dist/index.js"));
    assert_eq!(node.build.as_deref(), Some("pnpm build"));
    assert!(node.process.is_none());

    let err = m.lang(Some("python")).unwrap_err().to_string();
    assert!(err.contains("rust, node"), "{err}");
    assert!(m.warnings.is_empty(), "{:?}", m.warnings);
}

#[test]
fn a_lang_table_is_checked() {
    let no_command = LANGS.replacen("command = \"./git\"\n", "", 1);
    let err = ExtensionManifest::from_toml_str(&no_command, "git/orrery.toml").unwrap_err();
    assert!(err.to_string().contains("[lang.rust]"), "{err}");
    let dashed = LANGS.replacen("[lang.node]", "[lang.node-js]", 1);
    let err = ExtensionManifest::from_toml_str(&dashed, "git/orrery.toml").unwrap_err();
    assert!(err.to_string().contains("no `-`"), "{err}");
    let unknown = LANGS.replacen("[lang.rust]", "[lang.rust]\ntarget_cpu = \"x\"", 1);
    let m = ExtensionManifest::from_toml_str(&unknown, "git/orrery.toml").unwrap();
    assert!(
        m.warnings[0].contains("lang.rust.target_cpu"),
        "{:?}",
        m.warnings
    );
}

#[test]
fn hidden_defaults_off() {
    let m = ExtensionManifest::from_toml_str(PROCESS, "bg/orrery.toml").unwrap();
    assert!(!m.hidden);
    let src = PROCESS.replacen("[extension]", "[extension]\nhidden = true", 1);
    assert!(
        ExtensionManifest::from_toml_str(&src, "bg/orrery.toml")
            .unwrap()
            .hidden
    );
}

#[test]
fn both_old_shapes_load_unchanged_with_no_lang_table() {
    // `[extension] runtime` + `[process]`.
    let m = ExtensionManifest::from_toml_str(PROCESS, "bg/orrery.toml").unwrap();
    assert_eq!(m.runtime, RuntimeKind::Process);
    assert!(m.langs.is_empty() && m.languages().is_empty());
    assert!(m.lang(None).unwrap().is_none());
    assert!(m.warnings.is_empty());
    // Scaffolded: `api` and `runtime` at the top, `id` for the name.
    let scaffolded = r#"
api     = "orrery-ext/1"
runtime = "process"

[extension]
id      = "bg"
version = "0.1.0"

[process]
command = "./bg"
"#;
    let m = ExtensionManifest::from_toml_str(scaffolded, "bg/orrery.toml").unwrap();
    assert_eq!(m.runtime, RuntimeKind::Process);
    assert_eq!(m.name.as_str(), "bg");
    assert!(m.warnings.is_empty());
}

/// The relay ships as a hidden extension zip and is never started as one (0104 §4).
#[test]
fn a_hidden_package_offering_nothing_is_a_program_only() {
    let relay = include_str!("../../orrery-relay/orrery.toml");
    let m = ExtensionManifest::from_toml_str(relay, "relay/orrery.toml").unwrap();
    assert!(m.hidden && m.is_program_only());
    let m = ExtensionManifest::from_toml_str(CANONICAL, "orrery.toml").unwrap();
    assert!(!m.is_program_only());
}

/// The list's text conventions (CLAUDE.md, "Extension names and descriptions").
#[test]
fn listing_text_follows_the_conventions() {
    use orrery_ext_api::manifest::listing_problems;
    assert!(
        listing_problems(
            "Git",
            "Git status, diffs, commits and branches as agent tools."
        )
        .is_empty()
    );
    let bad = |d: &str| listing_problems("Agents", d).join("; ");
    assert!(bad("Decision 0021: agents as Markdown files, run through core.").contains("decision"));
    assert!(
        bad("Git tools reusing the knowledge in ade/src-tauri/src/git/.").contains("file paths")
    );
    assert!(bad("Runs `orrery-ratatui` with no components at all.").contains("no code"));
    assert!(bad("Ollama, as an Orrery provider: no credential needed.").contains("filler"));
    assert!(bad("No full stop at the end of this one").contains("full stop"));
    assert!(bad("two sentences here. And another one.").contains("capital"));
    assert!(bad("Two sentences here. And another one.").contains("one sentence"));
    assert!(bad("Too short.").contains("20 to 140"));
    assert!(
        listing_problems("Git.", "Git status, diffs and commits as tools.")
            .join(";")
            .contains("title")
    );
    let m = ExtensionManifest::from_toml_str(
        &format!("{CANONICAL}\n[listing]\ntitle = \"Build graph\"\ndescription = \"Which targets a change touches.\"\n"),
        "orrery.toml",
    )
    .unwrap();
    assert_eq!(m.listing.title.as_deref(), Some("Build graph"));
}

const VIEWER: &str = "api = \"orrery-ext/2\"\nruntime = \"none\"\n[extension]\nid = \"tables\"\nversion = \"0.1.0\"\n[pane.table]\nentry = \"views/table.tsx\"\ntitle = \"Table\"\n";

#[test]
fn opens_gives_a_declared_pane_its_endings() {
    let src = format!("{VIEWER}[opens]\ntable = [\"csv\", \"tsv\"]\n");
    let m = ExtensionManifest::from_toml_str(&src, "orrery.toml").expect("loads");
    assert_eq!(m.panes[0].opens, ["csv", "tsv"]);
    assert!(m.warnings.is_empty(), "{:?}", m.warnings);
}

#[test]
fn opens_refuses_an_unknown_pane_a_bad_ending_and_an_empty_list_with_the_fix() {
    let err = |opens: &str| {
        ExtensionManifest::from_toml_str(&format!("{VIEWER}[opens]\n{opens}\n"), "orrery.toml")
            .unwrap_err()
            .to_string()
    };
    let e = err("grid = [\"csv\"]");
    assert!(
        e.contains("declares no `[pane.grid]`: use one of table"),
        "{e}"
    );
    for bad in [".csv", "CSV", "*.csv", "", "drawio.svg"] {
        let e = err(&format!("table = [\"{bad}\"]"));
        assert!(e.contains("without dots, like \"csv\""), "{e}");
    }
    assert!(err("table = []").contains("lists 0 endings: name 1 to 32"));
    let many = vec!["\"a\""; 33].join(",");
    assert!(err(&format!("table = [{many}]")).contains("lists 33 endings: name 1 to 32"));
}

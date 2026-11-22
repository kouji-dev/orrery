//! The mod file's checks and shaping, moved here from the harness with the code.

use std::path::Path;

use orrery_ext_api::RuntimeKind;
use orrery_proto::Placement;
use orrery_proto::mods::{Feed, ModFile};
use serde_json::{Value, json};

use super::*;

fn file(v: Value) -> ModFile {
    serde_json::from_value(v).unwrap()
}

fn surface() -> Value {
    json!({"version": "1.0", "createSurface": {"surfaceId": "board", "catalogId": orrery_proto::a2ui::CATALOG_ID,
        "components": [{"id": "root", "component": "Button", "child": "l",
                        "action": {"event": {"name": "rerun", "context": {}}}},
                       {"id": "l", "component": "Text", "text": "Rerun"}]}})
}

#[test]
fn a_note_is_a_row_with_its_sections_and_newest_puts_the_last_first() {
    let row = note_row(
        "notes/standup/2026-11-07.md",
        "# 2026-11-07

## Done
- Decisions written
* Mockups drawn

## Next
- Pane tabs

## Blocked
",
    );
    assert_eq!(row["name"], "2026-11-07");
    assert_eq!(
        row["sections"]["done"],
        json!([{"text": "Decisions written"}, {"text": "Mockups drawn"}])
    );
    assert_eq!(row["sections"]["next"][0]["text"], "Pane tabs");
    assert_eq!(row["sections"]["blocked"], json!([]));
    let feed: Feed = serde_json::from_value(
        json!({"file": "n/*.md", "newest": true, "map": {"day": {"@path": "name"}}}),
    )
    .unwrap();
    let got = shape(&feed, json!([{"name": "a"}, {"name": "b"}]), 500).unwrap();
    assert_eq!(got, json!([{"day": "b"}, {"day": "a"}]));
}

#[test]
fn a_mod_file_is_checked_naming_the_json_path() {
    let limits = orrery_config::Limits::default();
    let ok = file(json!({"place": "band", "a2ui": surface()}));
    check(&ok, false, &limits).unwrap();
    // With no process, an event of its own goes nowhere.
    let (at, why) = check(&ok, true, &limits).unwrap_err();
    assert_eq!(at, "/a2ui/createSurface/components/0/action/event/name");
    assert!(why.contains("no process"), "{why}");
    let cases = [
        (
            json!({"on": [{"event": "turn.end", "do": [{"event": {"name": "prompt.send", "context": {"text": "x"}}}]}]}),
            "/on/0/do/0/event/name",
        ),
        (
            json!({"a2ui": surface(), "feeds": {"x": {"http": {"url": "http://example.com/a"}}}}),
            "/feeds/x/http/url",
        ),
        (
            json!({"a2ui": surface(), "feeds": {"x": {"http": {"url": "https://169.254.169.254/latest"}}}}),
            "/feeds/x/http/url",
        ),
        (
            json!({"a2ui": surface(), "feeds": {"x": {"http": {"url": "https://u:p@x.dev/"}}}}),
            "/feeds/x/http/url",
        ),
        (
            json!({"a2ui": surface(), "feeds": {"x": {"http": {"url": "https://x.dev/"}, "every": 5}}}),
            "/feeds/x/every",
        ),
        (
            json!({"a2ui": surface(), "feeds": {"x": {"file": "../secrets.json"}}}),
            "/feeds/x/file",
        ),
        (json!({"a2ui": surface(), "feeds": {"x": {}}}), "/feeds/x"),
        (json!({"a2ui": surface(), "match": "bash"}), "/match"),
        (json!({}), ""),
    ];
    for (v, want) in cases {
        let (at, why) = check(&file(v.clone()), false, &limits).unwrap_err();
        assert_eq!(at, want, "{v}: {why}");
    }
    // localhost over http, every 3s, is fine.
    check(&file(json!({"a2ui": surface(), "feeds": {"x": {"http": {"url": "http://localhost:3000/a"}, "every": 3}}})), false, &limits).unwrap();
}

#[test]
fn a_feed_is_selected_mapped_and_capped() {
    let feed: Feed = serde_json::from_value(json!({"http": {"url": "https://x.dev"}, "select": "/runs", "limit": 1,
        "map": {"name": {"@path": "name"}, "label": {"@call": "formatString", "args": {"value": "${name}: ${status}"}}}})).unwrap();
    let got = shape(
        &feed,
        json!({"runs": [{"name": "lint", "status": "ok"}, {"name": "e2e", "status": "bad"}]}),
        500,
    )
    .unwrap();
    assert_eq!(got, json!([{"name": "lint", "label": "lint: ok"}]));
    assert!(shape(&feed, json!({}), 500).unwrap_err().contains("/runs"));
}

#[test]
fn addresses_and_globs() {
    assert!(orrery_proto::mods::public("140.82.112.5".parse().unwrap()));
    for ip in [
        "10.0.0.1",
        "192.168.1.1",
        "127.0.0.1",
        "169.254.169.254",
        "100.64.0.1",
        "::1",
        "fd00::1",
        "::ffff:10.0.0.1",
    ] {
        assert!(!orrery_proto::mods::public(ip.parse().unwrap()), "{ip}");
    }
    assert!(
        wildcard("*.json", "a.json")
            && !wildcard("*.json", "a.jsonl")
            && wildcard("run-*-x.json", "run-7-x.json")
    );
}

/// Every mod file we ship loads as the host loads it, and its reach card says what it reaches.
#[test]
fn the_shipped_mods_load_and_their_reach_is_worked_out() {
    let ext = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../extensions");
    let limits = orrery_config::Limits::default();
    let load_in = |dir: &str, id: &str, file: &str| {
        load(
            &ext.join(dir),
            "x",
            id,
            file,
            &RuntimeKind::Declared,
            &limits,
        )
        .unwrap_or_else(|e| panic!("{dir}/{file}: {e}"))
    };
    let board = load_in("examples/pr-board", "board", "./pr_board.json");
    let r = board.reach();
    assert_eq!(r.hosts, ["api.github.com"]);
    assert!(r.prompts && r.files.is_empty() && r.creds.is_empty());
    let exit = load_in("examples/pr-board", "exit-code", "./exit_code.json");
    assert_eq!(exit.place, Some(Placement::AfterTool));
    assert_eq!(exit.matches.as_deref(), Some("bash"));
    let ci = load_in("examples/ci-watch-toml", "ci", "./ci.json");
    assert_eq!(ci.reach().files, [".ci/status.json"]);
    load_in("fixtures/ci-watch-declared", "ci", "./ci.json");
    let turns = load_in("fixtures/ci-watch-declared", "turns", "./turns.json");
    assert_eq!(turns.on.len(), 1);
    // A file that is not one names the JSON path.
    let dir = std::env::temp_dir().join(format!("orrery-mods-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(
        dir.join("bad.json"),
        r#"{"place": "band", "feeds": {"x": {"http": {"url": 3}}}}"#,
    )
    .unwrap();
    let why = load(
        &dir,
        "x",
        "bad",
        "bad.json",
        &RuntimeKind::Declared,
        &limits,
    )
    .unwrap_err();
    assert!(
        why.contains("[surface.bad]") && why.contains("/feeds/x/http/url"),
        "{why}"
    );
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn a_feed_url_takes_settings_in_its_path_and_says_which_one_is_missing() {
    let url = "https://api.github.com/repos/${/settings/repo}/pulls?state=${/settings/state}";
    let set = json!({ "repo": "rust-lang/rust", "state": "open & draft" });
    assert_eq!(
        place_settings(url, "pr-board", Some(&set)).unwrap(),
        "https://api.github.com/repos/rust-lang/rust/pulls?state=open%20%26%20draft"
    );
    let err = place_settings(url, "pr-board", None).unwrap_err();
    assert!(
        err.contains("`repo`") && err.contains("[extensions.pr-board]"),
        "{err}"
    );
    // The host stays literal: the reach card names it.
    let bad = Feed {
        http: Some(
            serde_json::from_value(json!({ "url": "https://${/settings/host}/x" })).unwrap(),
        ),
        ..Feed::default()
    };
    assert!(check_feed(&bad).is_err());
}

#[test]
fn a_button_that_sends_a_prompt_needs_run_send_in_the_manifest() {
    let dir = tempfile::tempdir().unwrap();
    let surface = json!({ "a2ui": { "version": "1.0", "createSurface": { "surfaceId": "s", "catalogId": orrery_proto::a2ui::CATALOG_ID,
        "components": [
            { "id": "root", "component": "Button", "child": "l", "action": { "event": { "name": "prompt.send", "context": { "text": "go" } } } },
            { "id": "l", "component": "Text", "text": "Go" } ] } } });
    std::fs::write(dir.path().join("s.json"), surface.to_string()).unwrap();
    let manifest = |requires: &str| {
        format!(
            "[extension]
api = \"orrery-ext/2\"
name = \"p\"
version = \"0.1.0\"
runtime = \"none\"

{requires}[surface.s]
path = \"./s.json\"
"
        )
    };
    std::fs::write(dir.path().join("orrery.toml"), manifest("")).unwrap();
    let limits = orrery_config::Limits::default();
    let err = load(
        dir.path(),
        "p",
        "s",
        "./s.json",
        &RuntimeKind::Declared,
        &limits,
    )
    .unwrap_err();
    assert!(err.contains("run.send") && err.contains("/a2ui"), "{err}");
    std::fs::write(
        dir.path().join("orrery.toml"),
        manifest(
            "[requires]
\"run.send\" = true

",
        ),
    )
    .unwrap();
    assert!(
        load(
            dir.path(),
            "p",
            "s",
            "./s.json",
            &RuntimeKind::Declared,
            &limits
        )
        .is_ok()
    );
}

#[test]
fn a_mod_with_no_process_cannot_ask_for_a_secret() {
    let dir = tempfile::tempdir().unwrap();
    let surface = json!({ "a2ui": { "version": "1.0", "createSurface": { "surfaceId": "s", "catalogId": orrery_proto::a2ui::CATALOG_ID,
        "components": [{ "id": "root", "component": "TextField", "label": "Key", "value": { "@path": "/key" },
            "metadata": { "extensions": { "dev_getorrery": { "secret": true } } } }] } } });
    std::fs::write(dir.path().join("s.json"), surface.to_string()).unwrap();
    let limits = orrery_config::Limits::default();
    let err = load(
        dir.path(),
        "p",
        "s",
        "./s.json",
        &RuntimeKind::Declared,
        &limits,
    )
    .unwrap_err();
    assert!(
        err.contains("secret") && err.contains("no process"),
        "{err}"
    );
}

#[test]
fn state_events_land_under_state() {
    let mut m = json!({ "state": { "n": 1 } });
    assert_eq!(
        state_event(&mut m, "state.inc", &json!({ "path": "/n" })).unwrap(),
        "/state/n"
    );
    state_event(
        &mut m,
        "state.append",
        &json!({ "path": "log", "value": "a" }),
    )
    .unwrap();
    state_event(
        &mut m,
        "state.set",
        &json!({ "path": "/state/x", "value": true }),
    )
    .unwrap();
    assert_eq!(m, json!({ "state": { "n": 2, "log": ["a"], "x": true } }));
    assert!(state_event(&mut m, "state.set", &json!({})).is_err());
}

#[test]
fn a_rule_fires_when_its_if_holds_and_reads_its_scope() {
    let rule: orrery_proto::mods::Rule = serde_json::from_value(json!({ "event": "feed.updated",
        "if": { "@path": "/event/added" },
        "do": [{ "event": { "name": "state.set", "context": { "path": "/seen", "value": { "@path": "/event/count" } } } }] })).unwrap();
    let model = json!({ "state": {}, "settings": {}, "host": {} });
    assert!(rule_actions(&rule, &scope(&model, json!({ "added": 0, "count": 3 }))).is_none());
    let got = rule_actions(&rule, &scope(&model, json!({ "added": 2, "count": 3 }))).unwrap();
    assert_eq!(
        got,
        [(
            "state.set".to_owned(),
            json!({ "path": "/seen", "value": 3 })
        )]
    );
}

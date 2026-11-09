//! `orrery ui preview` through the binary (plan 50, DX check): an A2UI surface
//! and its data model drawn at 80 and 40 columns, an unknown surface, a
//! component outside the catalog, a mod from a manifest with its reach card,
//! a mod a rule makes send a prompt, a path that never resolves (a warning,
//! exit 0), and `--fixture` writing a scenario the conformance loader replays.

mod common;

use std::path::{Path, PathBuf};

const SURFACE: &str = r#"{"catalogId":"https://getorrery.dev/a2ui/catalog/v1.json","components":[
  {"id":"root","component":"Column","children":{"componentId":"run","path":"/runs"}},
  {"id":"run","component":"Text","text":{"@call":"formatString","args":{"value":"${name}: ${status}"}}}]}"#;
const DATA: &str =
    r#"{"runs":[{"name":"build","status":"running"},{"name":"test","status":"failed"}]}"#;

fn write(dir: &Path, name: &str, text: &str) -> String {
    let path = dir.join(name);
    std::fs::write(&path, text).expect("the file is written");
    path.display().to_string()
}

fn preview(rest: &[&str]) -> std::process::Output {
    let mut args = vec!["ui".to_owned(), "preview".to_owned()];
    args.extend(rest.iter().map(|s| (*s).to_owned()));
    common::orrery(&args)
}

fn pr_board() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../../extensions/examples/pr-board")
}

#[test]
fn a_surface_and_its_data_draw_at_80_and_40_columns() {
    let dir = tempfile::tempdir().expect("a temp dir");
    let surface = write(dir.path(), "runs.json", SURFACE);
    let data = write(dir.path(), "data.json", DATA);
    for width in ["80", "40"] {
        let out = preview(&[&surface, "--data", &data, "--width", width, "--mono"]);
        assert!(
            out.status.success(),
            "{}",
            String::from_utf8_lossy(&out.stderr)
        );
        let text = String::from_utf8_lossy(&out.stdout);
        assert!(
            text.contains("build: running") && text.contains("test: failed"),
            "{text}"
        );
        assert!(!text.contains('\x1b'), "a pipe gets no escapes: {text:?}");
        let cols: usize = width.parse().expect("a number");
        assert!(
            text.lines().all(|l| l.chars().count() <= cols),
            "fits {width}: {text}"
        );
    }
}

#[test]
fn an_unknown_surface_fails_with_the_fix() {
    let out = preview(&["nobody.nothing"]);
    assert_eq!(out.status.code(), Some(2));
    let err = String::from_utf8_lossy(&out.stderr);
    assert!(
        err.contains("unknown surface `nobody.nothing`") && err.contains("orrery ui preview"),
        "{err}"
    );
}

#[test]
fn a_component_outside_the_catalog_names_its_path() {
    let dir = tempfile::tempdir().expect("a temp dir");
    let surface = write(
        dir.path(),
        "s.json",
        r#"{"catalogId":"https://getorrery.dev/a2ui/catalog/v1.json","components":[{"id":"root","component":"Modal"}]}"#,
    );
    let out = preview(&[&surface]);
    assert_eq!(out.status.code(), Some(2));
    let err = String::from_utf8_lossy(&out.stderr);
    assert!(
        err.contains("/components/0/component") && err.contains("Modal"),
        "{err}"
    );
}

#[test]
fn a_mod_from_its_manifest_draws_and_prints_its_reach() {
    let dir = pr_board();
    let manifest = dir.join("orrery.toml").display().to_string();
    let data = dir.join("preview.json").display().to_string();
    let out = preview(&[&manifest, "--name", "board", "--data", &data, "--mono"]);
    let err = String::from_utf8_lossy(&out.stderr);
    assert!(out.status.success(), "{err}");
    assert!(
        err.contains("fetches from  api.github.com") && err.contains("prompts"),
        "the reach card: {err}"
    );
    let board = String::from_utf8_lossy(&out.stdout).into_owned();
    for want in [
        "need review",
        "CI failing",
        "reviewed today",
        "[ All ]",
        "#214 A2UI surfaces",
        "ana · 2 h ago",
        "[ Review ]",
        "[ Open ]",
    ] {
        assert!(board.contains(want), "the mockup's {want}: {board}");
    }
    // Standup, the pane's second tab: today's note, then the last days.
    let out = preview(&[
        &manifest, "--name", "standup", "--data", &data, "--mono", "--width", "60",
    ]);
    let err = String::from_utf8_lossy(&out.stderr);
    assert!(out.status.success(), "{err}");
    assert!(
        err.contains("reads         notes/standup/*.md"),
        "the reach card: {err}"
    );
    let standup = String::from_utf8_lossy(&out.stdout);
    for want in [
        "Today · 2026-11-08.md",
        "Done",
        "Decisions 0122-0126 written",
        "Blocked",
        "[ Draft today's note ]",
        "2026-11-07  next: Plan 49 checks",
    ] {
        assert!(standup.contains(want), "the mockup's {want}: {standup}");
    }
}

#[test]
fn a_rule_that_sends_a_prompt_is_refused() {
    let dir = tempfile::tempdir().expect("a temp dir");
    let file = write(
        dir.path(),
        "m.json",
        r#"{"on":[{"event":"turn.end","do":[{"event":{"name":"prompt.send","context":{"text":"go"}}}]}]}"#,
    );
    let out = preview(&[&file]);
    assert_eq!(out.status.code(), Some(2));
    let err = String::from_utf8_lossy(&out.stderr);
    assert!(
        err.contains("/on/0") && err.contains("prompt.stage"),
        "{err}"
    );
}

#[test]
fn a_path_that_never_resolves_is_a_warning() {
    let dir = tempfile::tempdir().expect("a temp dir");
    let surface = write(
        dir.path(),
        "s.json",
        r#"{"catalogId":"https://getorrery.dev/a2ui/catalog/v1.json","components":[
          {"id":"root","component":"Text","text":{"@call":"formatString","args":{"value":"CI ${/missing}"}}}]}"#,
    );
    let out = preview(&[&surface, "--mono"]);
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    let err = String::from_utf8_lossy(&out.stderr);
    assert!(
        err.contains("`/missing`") && err.contains("/components/0/text"),
        "{err}"
    );
    assert!(String::from_utf8_lossy(&out.stdout).contains("CI"));
}

#[test]
fn fixture_writes_a_scenario_the_conformance_loader_replays() {
    let dir = tempfile::tempdir().expect("a temp dir");
    let surface = write(dir.path(), "runs.json", SURFACE);
    let data = write(dir.path(), "data.json", DATA);
    let fixture = dir.path().join("catalog-runs.jsonl");
    let out = preview(&[
        &surface,
        "--data",
        &data,
        "--fixture",
        &fixture.display().to_string(),
    ]);
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    let scenario = orrery_client::conformance::load(&fixture).expect("the scenario loads");
    orrery_client::conformance::run(&scenario).expect("its expect matches the store");
    let text = std::fs::read_to_string(&fixture).expect("written");
    assert!(
        text.contains(r#""component":"preview.runs""#)
            && text.contains(r#""data":"/data/preview/runs""#),
        "{text}"
    );
}

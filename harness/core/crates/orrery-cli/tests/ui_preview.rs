//! `orrery ui preview` through the binary (plan 42, DX check): a structure and
//! its data drawn at 80 and 40 columns, an unknown component, data that
//! misses its schema, an undeclared action, a pointer that never resolves
//! (a warning, exit 0), and `--fixture` writing a scenario the conformance
//! loader replays.

mod common;

use std::path::Path;

const STRUCTURE: &str = r#"{"type":"column","children":{"$data":"/runs","each":{"type":"text","value":"${/name}: ${/status}"}}}"#;
const DATA: &str =
    r#"{"runs":[{"name":"build","status":"running"},{"name":"test","status":"failed"}]}"#;

const MANIFEST: &str = r#"[extension]
api     = "orrery-ext/1"
name    = "panel"
version = "0.1.0"
runtime = "none"

[[provides.components]]
name      = "runs"
summary   = "The runs"
structure = { type = "column", children = { "$data" = "/runs", each = { type = "text", value = "${/name}" } } }
schema    = { type = "object", properties = { runs = { type = "array" } } }

[[provides.components]]
name      = "rerun"
summary   = "A button with an action nobody declared"
structure = { type = "button", label = "Rerun", action = "rerun" }
"#;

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

#[test]
fn a_structure_and_its_data_draw_at_80_and_40_columns() {
    let dir = tempfile::tempdir().expect("a temp dir");
    let structure = write(dir.path(), "runs.json", STRUCTURE);
    let data = write(dir.path(), "data.json", DATA);
    for width in ["80", "40"] {
        let out = preview(&[&structure, "--data", &data, "--width", width, "--mono"]);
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
fn an_unknown_component_fails_with_the_fix() {
    let out = preview(&["nobody.nothing"]);
    assert_eq!(out.status.code(), Some(2));
    let err = String::from_utf8_lossy(&out.stderr);
    assert!(
        err.contains("unknown component `nobody.nothing`") && err.contains("orrery ui preview"),
        "{err}"
    );
}

#[test]
fn data_that_misses_its_schema_names_the_path() {
    let dir = tempfile::tempdir().expect("a temp dir");
    let manifest = write(dir.path(), "orrery.toml", MANIFEST);
    let data = write(dir.path(), "data.json", r#"{"runs":"not a list"}"#);
    let out = preview(&[&manifest, "--name", "runs", "--data", &data]);
    assert_eq!(out.status.code(), Some(2));
    let err = String::from_utf8_lossy(&out.stderr);
    assert!(err.contains("`/runs`") && err.contains("schema"), "{err}");
}

#[test]
fn an_undeclared_action_names_the_table_to_add() {
    let dir = tempfile::tempdir().expect("a temp dir");
    let manifest = write(dir.path(), "orrery.toml", MANIFEST);
    let out = preview(&[&manifest, "--name", "rerun"]);
    assert_eq!(out.status.code(), Some(2));
    let err = String::from_utf8_lossy(&out.stderr);
    assert!(err.contains("[provides.actions.rerun]"), "{err}");
}

#[test]
fn a_pointer_that_never_resolves_is_a_warning() {
    let dir = tempfile::tempdir().expect("a temp dir");
    let structure = write(
        dir.path(),
        "s.json",
        r#"{"type":"text","value":"CI ${/missing}"}"#,
    );
    let out = preview(&[&structure, "--mono"]);
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    let err = String::from_utf8_lossy(&out.stderr);
    assert!(
        err.contains("`/missing`") && err.contains("/value"),
        "{err}"
    );
    assert!(String::from_utf8_lossy(&out.stdout).contains("CI"));
}

#[test]
fn fixture_writes_a_scenario_the_conformance_loader_replays() {
    let dir = tempfile::tempdir().expect("a temp dir");
    let structure = write(dir.path(), "runs.json", STRUCTURE);
    let data = write(dir.path(), "data.json", DATA);
    let fixture = dir.path().join("catalog-runs.jsonl");
    let out = preview(&[
        &structure,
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

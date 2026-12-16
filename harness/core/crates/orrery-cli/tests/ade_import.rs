//! `orrery ade import --source cmux` on the real binary, in a home of its own (decision 0176): `--from` reads cmux's
//! saved file on any system, in text and `--json`; a problem is an answer to `--check` and a refusal to an import.

mod common;

use std::path::{Path, PathBuf};
use std::process::{Command, Output, Stdio};

use common::{home_with, workspace};
use serde_json::Value;

fn orrery(dir: &Path, home: &Path, args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_orrery"))
        .env("ORRERY_SHIPPED_DIR", common::shipped())
        .env("HOME", home)
        .env("USERPROFILE", home)
        .env("NO_COLOR", "1")
        .env_remove("ORRERY_HOME")
        .arg("--workspace")
        .arg(dir)
        .args(args)
        .stdin(Stdio::null())
        .output()
        .expect("the orrery binary runs")
}

fn said(out: &Output) -> String {
    format!(
        "{}{}",
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    )
}

/// orrery-cli-core's fixture `name`, its `$DIR` made folders under `root`.
fn fixture(name: &str, root: &Path) -> PathBuf {
    let src = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../orrery-cli-core/tests/fixtures/cmux")
        .join(name);
    let raw = std::fs::read_to_string(src).expect("the fixture");
    for sub in ["shop/wt", "infra"] {
        std::fs::create_dir_all(root.join(sub)).unwrap();
    }
    let out = root.join(name);
    std::fs::write(
        &out,
        raw.replace("$DIR", &root.display().to_string().replace('\\', "/")),
    )
    .unwrap();
    out
}

#[test]
fn cmux_check_import_and_a_second_run_in_text_and_json() {
    let (dir, home) = (workspace(), home_with(""));
    let file = fixture("session-com.cmuxterm.app.json", home.path());
    let from = file.to_str().unwrap();
    let config = home.path().join(".orrery").join("config-ade.toml");

    let out = orrery(
        dir.path(),
        home.path(),
        &[
            "ade", "import", "--source", "cmux", "--from", from, "--check", "--json",
        ],
    );
    assert!(out.status.success(), "{}", said(&out));
    let v: Value = serde_json::from_slice(&out.stdout).expect("JSON");
    assert_eq!(
        (
            v["source"].as_str(),
            v["state"].as_str(),
            v["version"].as_u64()
        ),
        (Some("cmux"), Some("found"), Some(1))
    );
    assert_eq!(
        (v["projects"].as_u64(), v["agents"].as_u64()),
        (Some(3), Some(5))
    );
    assert_eq!(v["savedAt"], "2026-12-08T10:00:00Z");
    assert_eq!(
        v["old"]["projects"][0]["tab"]["panes"],
        serde_json::json!(["p1", "p2"])
    );
    assert_eq!(v["behind"]["hosts"], serde_json::json!(["github.com"]));
    assert!(!config.exists(), "--check writes nothing");

    let out = orrery(
        dir.path(),
        home.path(),
        &[
            "ade", "import", "--source", "cmux", "--from", from, "--check",
        ],
    );
    let text = said(&out);
    assert!(
        text.contains("found 3 workspaces and 5 terminals")
            && text.contains("stays behind: 1 browser tab (github.com)"),
        "{text}"
    );

    let out = orrery(
        dir.path(),
        home.path(),
        &["ade", "import", "--source", "cmux", "--from", from],
    );
    assert!(out.status.success(), "{}", said(&out));
    assert!(
        said(&out).contains("brought over 3 new projects"),
        "{}",
        said(&out)
    );
    let toml = std::fs::read_to_string(&config).unwrap();
    assert!(
        toml.contains("[migration]") && toml.contains("cmux = \"imported\""),
        "{toml}"
    );

    let out = orrery(
        dir.path(),
        home.path(),
        &[
            "ade", "import", "--source", "cmux", "--from", from, "--json",
        ],
    );
    let v: Value = serde_json::from_slice(&out.stdout).expect("JSON");
    assert_eq!(
        v["imported"],
        serde_json::json!({ "projects": 0, "agents": 0 }),
        "a second run adds nothing"
    );
}

#[test]
fn cmux_problems_are_answers_to_check_and_refusals_to_an_import() {
    let (dir, home) = (workspace(), home_with(""));
    let v2 = fixture("version-2.json", home.path());
    let bad = fixture("garbage.json", home.path());

    let out = orrery(
        dir.path(),
        home.path(),
        &[
            "ade",
            "import",
            "--source",
            "cmux",
            "--from",
            v2.to_str().unwrap(),
            "--check",
            "--json",
        ],
    );
    assert!(out.status.success(), "{}", said(&out));
    let v: Value = serde_json::from_slice(&out.stdout).expect("JSON");
    assert_eq!(
        (v["state"].as_str(), v["found"].as_bool()),
        (Some("format"), Some(false))
    );
    assert!(
        v["problem"]
            .as_str()
            .unwrap()
            .contains("newer format (version 2): update Orrery"),
        "{v}"
    );

    for json in [true, false] {
        let mut args = vec![
            "ade",
            "import",
            "--source",
            "cmux",
            "--from",
            v2.to_str().unwrap(),
        ];
        if json {
            args.push("--json");
        }
        let out = orrery(dir.path(), home.path(), &args);
        assert!(!out.status.success(), "an import refuses it");
        assert!(
            said(&out).contains("version 2") && said(&out).contains("Settings › Updates"),
            "{}",
            said(&out)
        );
    }
    let out = orrery(
        dir.path(),
        home.path(),
        &[
            "ade",
            "import",
            "--source",
            "cmux",
            "--from",
            bad.to_str().unwrap(),
            "--check",
        ],
    );
    assert!(
        said(&out).contains("is not cmux's saved session"),
        "{}",
        said(&out)
    );

    if !cfg!(target_os = "macos") {
        let out = orrery(
            dir.path(),
            home.path(),
            &["ade", "import", "--source", "cmux", "--check", "--json"],
        );
        let v: Value = serde_json::from_slice(&out.stdout).expect("JSON");
        assert_eq!(v["state"], "os");
        let out = orrery(
            dir.path(),
            home.path(),
            &["ade", "import", "--source", "cmux"],
        );
        assert!(
            !out.status.success() && said(&out).contains("cmux runs on macOS only"),
            "{}",
            said(&out)
        );
    }
    let out = orrery(
        dir.path(),
        home.path(),
        &["ade", "import", "--source", "cmux", "--skip"],
    );
    assert!(out.status.success(), "{}", said(&out));
    let toml =
        std::fs::read_to_string(home.path().join(".orrery").join("config-ade.toml")).unwrap();
    assert!(toml.contains("cmux = \"skipped\""), "{toml}");
}

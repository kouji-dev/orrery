//! The first run (decision 0103, plan 46 step 7): `~/.orrery/` set up, the
//! defaults installed from a **fixture release** (`ORRERY_GITHUB_API` naming a
//! folder laid out like the GitHub API), their source recorded (0104 §8).
//! No network, no paid provider: the only model is the fixture provider.

mod common;

use std::path::{Path, PathBuf};
use std::process::{Command, Output, Stdio};

use sha2::{Digest, Sha256};

const VERSION: &str = env!("CARGO_PKG_VERSION");

fn ratatui() -> String {
    // The real manifest, at this version: a fixture that drifts from it tests nothing.
    include_str!("../../../../clients/ratatui/package/orrery.toml")
        .replace("version = \"0.1.0\"", &format!("version = \"{VERSION}\""))
}

fn openai_compat() -> String {
    format!(
        r#"[extension]
api = "orrery-ext/1"
name = "openai-compat"
version = "{VERSION}"
runtime = "process"

[provides]
providers = ["openai-compat"]

[process]
command = "./orrery-ext-provider-openai-compat"
channel = "pipe"
"#
    )
}

/// `orrery-releases` at `harness-v<this version>`: the two zips (packed by
/// `orrery ext pack`, with placeholder programs) and their `SHA256SUMS`.
fn builtin() -> String {
    format!(
        r#"api = "orrery-ext/1"
runtime = "process"

[extension]
id = "builtin"
version = "{VERSION}"

[provides]
tools = ["read"]

[process]
command = "./orrery-ext-tools-builtin"
channel = "pipe"
"#
    )
}

fn release() -> tempfile::TempDir {
    let rel = tempfile::tempdir().unwrap();
    let dl = rel.path().join("dl");
    std::fs::create_dir_all(&dl).unwrap();
    for (manifest, program) in [
        (ratatui(), "orrery-ratatui"),
        (openai_compat(), "orrery-ext-provider-openai-compat"),
        (builtin(), "orrery-ext-tools-builtin"),
    ] {
        let ext = tempfile::tempdir().unwrap();
        std::fs::write(ext.path().join("orrery.toml"), manifest).unwrap();
        std::fs::write(ext.path().join(program), "not a program").unwrap();
        let packed = Command::new(env!("CARGO_BIN_EXE_orrery"))
            .args(["ext", "pack"])
            .arg(ext.path())
            .args(["--lang", "rust", "--out"])
            .arg(&dl)
            .output()
            .unwrap();
        assert!(packed.status.success(), "{}", said(&packed));
    }
    let mut sums = String::new();
    let mut assets = Vec::new();
    for entry in std::fs::read_dir(&dl).unwrap() {
        let path = entry.unwrap().path();
        let name = path.file_name().unwrap().to_string_lossy().into_owned();
        let hash: String = Sha256::digest(std::fs::read(&path).unwrap())
            .iter()
            .map(|b| format!("{b:02x}"))
            .collect();
        sums.push_str(&format!("{hash}  {name}\n"));
        assets.push(asset(&name, &path));
    }
    let sums_path = dl.join("SHA256SUMS");
    std::fs::write(&sums_path, sums).unwrap();
    assets.push(asset("SHA256SUMS", &sums_path));
    let tags = rel
        .path()
        .join("repos/kouji-dev/orrery-releases/releases/tags");
    std::fs::create_dir_all(&tags).unwrap();
    let body = serde_json::json!({
        "tag_name": format!("harness-v{VERSION}"),
        "draft": false,
        "assets": assets,
    });
    std::fs::write(tags.join(format!("harness-v{VERSION}")), body.to_string()).unwrap();
    rel
}

fn asset(name: &str, path: &Path) -> serde_json::Value {
    serde_json::json!({ "name": name, "browser_download_url": path.display().to_string() })
}

fn said(out: &Output) -> String {
    format!(
        "{}{}",
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    )
}

/// Run `orrery` in `home`, with `shipped` as the only other extensions and
/// GitHub at `api`.
fn orrery(home: &Path, shipped: &Path, api: &str, args: &[String]) -> Output {
    let mut cmd = Command::new(env!("CARGO_BIN_EXE_orrery"));
    for var in common::PROVIDER_KEYS {
        cmd.env_remove(var);
    }
    cmd.args(args)
        .env("HOME", home)
        .env("USERPROFILE", home)
        .env("ProgramData", home.join("ProgramData"))
        .env("ORRERY_SHIPPED_DIR", shipped)
        .env("ORRERY_GITHUB_API", api)
        // Never `gh auth token`: the fixture needs no token.
        .env("GITHUB_TOKEN", "fixture")
        .env("COLUMNS", "100")
        .stdin(Stdio::null())
        .output()
        .expect("the orrery binary runs")
}

fn where_(dir: &Path) -> Vec<String> {
    vec![
        "--workspace".to_owned(),
        dir.display().to_string(),
        "--state-dir".to_owned(),
        dir.join(".orrery").display().to_string(),
    ]
}

fn config(home: &Path) -> (String, toml::Table) {
    let text = std::fs::read_to_string(home.join(".orrery/config.toml")).expect("config.toml");
    let table = text.parse::<toml::Table>().expect("config.toml parses");
    (text, table)
}

fn assert_recorded(table: &toml::Table, id: &str) {
    let ext = &table["extensions"][id];
    assert_eq!(ext["version"].as_str(), Some(VERSION), "{table:#?}");
    let source = ext["source"].as_str().unwrap_or_default();
    assert!(
        source.contains("kouji-dev/orrery-releases"),
        "{id} source: {source}"
    );
}

#[test]
fn a_fresh_home_gets_its_config_and_the_defaults() {
    let home = tempfile::tempdir().unwrap();
    let nothing = tempfile::tempdir().unwrap();
    let rel = release();
    let ws = common::workspace();
    let out = orrery(
        home.path(),
        nothing.path(),
        &rel.path().display().to_string(),
        &where_(ws.path()),
    );
    let text = said(&out);
    // Not a terminal: one plain line per extension, nothing rewritten.
    for line in [
        "installing ratatui (1 of 3)",
        "installing openai-compat (2 of 3)",
        "installing builtin (3 of 3)",
        "installed ratatui, openai-compat, builtin",
    ] {
        assert!(text.contains(line), "{line}: {text}");
    }
    for id in ["ratatui", "openai-compat", "builtin"] {
        assert!(
            home.path()
                .join(".orrery/extensions")
                .join(id)
                .join("orrery.toml")
                .is_file(),
            "{id} installed: {text}"
        );
    }
    let (_, table) = config(home.path());
    assert_eq!(table["ui"]["default"].as_str(), Some("ratatui"));
    assert_recorded(&table, "ratatui");
    assert_recorded(&table, "openai-compat");

    // A second run installs nothing more.
    let again = orrery(
        home.path(),
        nothing.path(),
        &rel.path().display().to_string(),
        &where_(ws.path()),
    );
    assert!(!said(&again).contains("installing "), "{}", said(&again));
}

#[test]
fn an_existing_config_keeps_its_comments_and_only_gains_missing_keys() {
    let original =
        "# my own settings\n[providers.groq]\n# keep this one\nbaseUrl = \"http://127.0.0.1:9\"\n";
    let home = common::home_with(original);
    let nothing = tempfile::tempdir().unwrap();
    let rel = release();
    let ws = common::workspace();
    let out = orrery(
        home.path(),
        nothing.path(),
        &rel.path().display().to_string(),
        &where_(ws.path()),
    );
    let (text, table) = config(home.path());
    assert!(text.starts_with(original), "{text}\n---\n{}", said(&out));
    assert_eq!(
        table["providers"]["groq"]["baseUrl"].as_str(),
        Some("http://127.0.0.1:9")
    );
    assert_eq!(table["ui"]["default"].as_str(), Some("ratatui"));
    assert_recorded(&table, "openai-compat");
}

#[test]
fn offline_names_what_is_missing_and_the_commands() {
    let home = tempfile::tempdir().unwrap();
    let nothing = tempfile::tempdir().unwrap();
    let ws = common::workspace();
    // Nothing listens on the discard port: the connection is refused.
    let out = orrery(
        home.path(),
        nothing.path(),
        "http://127.0.0.1:9",
        &where_(ws.path()),
    );
    let text = said(&out);
    assert_eq!(out.status.code(), Some(6), "{text}");
    assert!(
        text.contains("Could not install the defaults: no network"),
        "{text}"
    );
    assert!(text.contains("orrery install ratatui"), "{text}");
    assert!(text.contains("once connected"), "{text}");
    assert!(text.contains("orrery install openai-compat"), "{text}");
    // The reason once, with no URL: all three failed the same way.
    assert_eq!(
        text.matches("Could not reach 127.0.0.1:9").count(),
        1,
        "{text}"
    );
    assert!(!text.contains("http://"), "{text}");
    assert!(!home.path().join(".orrery/extensions/ratatui").exists());
    // The config is still set up.
    assert!(home.path().join(".orrery/config.toml").is_file());
}

/// `run -p` and `--json` never install a client (0103 §5).
#[test]
fn run_and_json_install_no_client() {
    let home = tempfile::tempdir().unwrap();
    let rel = release();
    let api = rel.path().display().to_string();
    let ws = common::workspace();

    // The fixture provider is the only extension: the provider role is filled.
    let shipped = tempfile::tempdir().unwrap();
    copy_dir(
        &common::shipped().join("fixture"),
        &shipped.path().join("fixture"),
    );
    let base = common::base(ws.path(), &["text-turn.jsonl"]);
    for rest in [&["run", "-p", "hi"][..], &["run", "-p", "hi", "--json"][..]] {
        let out = orrery(
            home.path(),
            shipped.path(),
            &api,
            &common::args(&base, rest),
        );
        assert_eq!(out.status.code(), Some(0), "{}", said(&out));
        // Only the tools: the provider role is filled and `run` draws for nobody.
        let text = said(&out);
        assert!(
            !text.contains("ratatui") && !text.contains("openai-compat"),
            "{text}"
        );
    }
    assert!(home.path().join(".orrery/config.toml").is_file());
    assert!(!home.path().join(".orrery/extensions/ratatui").exists());

    // With no provider at all, `run -p` installs the provider and still no client.
    let nothing = tempfile::tempdir().unwrap();
    let out = orrery(
        home.path(),
        nothing.path(),
        &api,
        &common::args(&where_(ws.path()), &["run", "-p", "hi", "--json"]),
    );
    let text = said(&out);
    assert!(text.contains("installing openai-compat (1 of 1)"), "{text}");
    assert!(
        home.path()
            .join(".orrery/extensions/openai-compat")
            .is_dir()
    );
    assert!(!home.path().join(".orrery/extensions/ratatui").exists());
}

fn copy_dir(from: &Path, to: &PathBuf) {
    std::fs::create_dir_all(to).unwrap();
    for entry in std::fs::read_dir(from).unwrap() {
        let entry = entry.unwrap();
        let dest = to.join(entry.file_name());
        if entry.file_type().unwrap().is_dir() {
            copy_dir(&entry.path(), &dest);
        } else {
            std::fs::copy(entry.path(), dest).unwrap();
        }
    }
}

/// `ORRERY_HOME` is the user layer: a dev build tested beside an installed
/// Orrery never reads or writes `~/.orrery`.
#[test]
fn orrery_home_replaces_the_user_folder() {
    let home = tempfile::tempdir().unwrap();
    let dev = tempfile::tempdir().unwrap();
    let rel = release();
    let ws = common::workspace();
    let nothing = tempfile::tempdir().unwrap();
    let mut cmd = Command::new(env!("CARGO_BIN_EXE_orrery"));
    for var in common::PROVIDER_KEYS {
        cmd.env_remove(var);
    }
    let out = cmd
        .args(where_(ws.path()))
        .args(["run", "-p", "hi", "--json"])
        .env("HOME", home.path())
        .env("USERPROFILE", home.path())
        .env("ProgramData", home.path().join("ProgramData"))
        .env("ORRERY_HOME", dev.path())
        .env("ORRERY_SHIPPED_DIR", nothing.path())
        .env("ORRERY_GITHUB_API", rel.path())
        .env("GITHUB_TOKEN", "fixture")
        .stdin(Stdio::null())
        .output()
        .unwrap();
    let text = said(&out);
    assert!(dev.path().join("config.toml").is_file(), "{text}");
    assert!(
        dev.path()
            .join("extensions/openai-compat/orrery.toml")
            .is_file(),
        "{text}"
    );
    assert!(!home.path().join(".orrery").exists(), "{text}");
}

/// What `pnpm orrery:build` stages: `<id>/orrery.toml` and its program, one
/// folder each, for `[registry] extensionSources`.
fn staged() -> tempfile::TempDir {
    let dir = tempfile::tempdir().unwrap();
    for (id, manifest, program) in [
        ("ratatui", ratatui(), "orrery-ratatui"),
        (
            "openai-compat",
            openai_compat(),
            "orrery-ext-provider-openai-compat",
        ),
        ("builtin", builtin(), "orrery-ext-tools-builtin"),
    ] {
        let ext = dir.path().join(id);
        std::fs::create_dir_all(&ext).unwrap();
        std::fs::write(ext.join("orrery.toml"), manifest).unwrap();
        std::fs::write(ext.join(program), "not a program").unwrap();
    }
    dir
}

/// A home whose user config sets `[registry] extensionSources = [<dir>]`.
fn home_with_sources(dir: &Path) -> tempfile::TempDir {
    common::home_with(&format!(
        "[registry]\nextensionSources = ['{}']\n",
        dir.display()
    ))
}

/// The defaults install from the folders, never the network (GitHub points at
/// a closed port), and are recorded as `path:<folder>`.
#[test]
fn extension_sources_install_the_defaults_from_the_folder() {
    let src = staged();
    let home = home_with_sources(src.path());
    let nothing = tempfile::tempdir().unwrap();
    let ws = common::workspace();
    let out = orrery(
        home.path(),
        nothing.path(),
        "http://127.0.0.1:9",
        &where_(ws.path()),
    );
    let text = said(&out);
    assert!(text.contains("installed ratatui"), "{text}");
    let (_, table) = config(home.path());
    for id in ["ratatui", "openai-compat", "builtin"] {
        assert!(
            home.path()
                .join(".orrery/extensions")
                .join(id)
                .join("orrery.toml")
                .is_file(),
            "{id} installed: {text}"
        );
        let source = table["extensions"][id]["source"]
            .as_str()
            .unwrap_or_default();
        assert_eq!(
            source,
            format!("path:{}", src.path().join(id).display()),
            "{id}: {text}"
        );
    }
}

/// An id in none of the folders names them and the build; nothing falls back
/// to GitHub.
#[test]
fn extension_sources_without_the_id_name_the_folders_and_the_build() {
    let src = staged();
    let home = home_with_sources(src.path());
    let nothing = tempfile::tempdir().unwrap();
    let ws = common::workspace();
    let out = orrery(
        home.path(),
        nothing.path(),
        "http://127.0.0.1:9",
        &common::args(&where_(ws.path()), &["install", "git", "--yes"]),
    );
    let text = said(&out);
    assert_ne!(out.status.code(), Some(0), "{text}");
    assert!(text.contains("pnpm orrery:build"), "{text}");
    assert!(text.contains(&src.path().display().to_string()), "{text}");
}

/// A value that is not a folder fails naming the key and the fix.
#[test]
fn extension_sources_that_are_not_folders_fail_with_the_fix() {
    let home = common::home_with("[registry]\nextensionSources = ['relative/extensions']\n");
    let nothing = tempfile::tempdir().unwrap();
    let ws = common::workspace();
    let out = orrery(
        home.path(),
        nothing.path(),
        "http://127.0.0.1:9",
        &common::args(&where_(ws.path()), &["install", "git", "--yes"]),
    );
    let text = said(&out);
    assert_eq!(out.status.code(), Some(2), "{text}");
    assert!(
        text.contains("[registry] extensionSources") && text.contains("relative"),
        "{text}"
    );
}

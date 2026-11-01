//! Decision 0083: asking and telling the person, at the edges a script hits.
//!
//! - `run -p` sets no asker, so every ask kind is refused, saying why.
//! - A manifest binding a reserved key is refused at install, naming it.
//! - `[keys]` in config may not take a reserved key either.

use orrery_ext_api::ExtensionManifest;
use orrery_ext_api::offer::ExtRegistry;

#[tokio::test]
async fn an_ask_with_nobody_to_answer_is_refused_saying_why() {
    // What `orrery run` hands an extension's `person/ask`, whatever its kind:
    // the registry has no asker.
    let offers = ExtRegistry::new();
    let why = offers
        .ask_person("Which branch?", &["main".to_owned(), "dev".to_owned()])
        .await
        .expect_err("nobody can answer under `run`");
    assert!(why.contains("non-interactive"), "{why}");
}

const KEYED: &str = r#"
[extension]
api     = "orrery-ext/1"
name    = "git-keys"
version = "0.1.0"
runtime = "node"

[[provides.keys]]
key     = "KEY"
command = "git.status"
"#;

fn manifest(key: &str) -> Result<ExtensionManifest, String> {
    ExtensionManifest::from_toml_str(&KEYED.replace("KEY", key), "git-keys/orrery.toml")
        .map_err(|e| e.to_string())
}

#[test]
fn a_key_binds_a_command() {
    let m = manifest("ctrl+g").expect("a free key");
    assert_eq!(m.provides.keys[0].key, "ctrl+g");
    assert_eq!(m.provides.keys[0].command, "git.status");
}

#[test]
fn a_reserved_key_is_refused_naming_it() {
    for (written, named) in [
        ("Esc", "esc"),
        ("escape", "esc"),
        ("^C", "ctrl+c"),
        ("ctrl+d", "ctrl+d"),
        ("Enter", "enter"),
        ("tab", "tab"),
    ] {
        let why = manifest(written).expect_err(written);
        assert!(
            why.contains(written) && why.contains(named),
            "{written}: {why}"
        );
    }
}

#[test]
fn a_reserved_key_in_config_is_refused_with_its_line() {
    let dir = tempfile::tempdir().expect("a temp dir");
    let user = dir.path().join("user");
    std::fs::create_dir_all(&user).unwrap();
    std::fs::write(
        user.join(orrery_config::CONFIG_FILE),
        "[keys]\n\"ctrl+g\" = \"git.status\"\n\"^D\" = \"quit\"\n",
    )
    .unwrap();
    let mut paths = orrery_config::ConfigPaths::for_workspace(dir.path());
    paths.user_dir = Some(user);
    let resolved =
        orrery_config::resolve(&orrery_config::StartupCtx::new(paths)).expect("resolves");
    let why = resolved.keys().expect_err("^D is the host's").to_string();
    assert!(why.contains("^D") && why.contains("ctrl+d"), "{why}");
}

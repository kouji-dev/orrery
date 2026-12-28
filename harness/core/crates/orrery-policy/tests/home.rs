//! Orrery's own folder is closed to an agent's file tools, whatever the rules say.

mod common;

use std::path::{Path, PathBuf};

use common::{Workspace, wide_scope};
use orrery_policy::{PendingCall, PolicyBuilder, PolicyEngine, Verdict};
use orrery_proto::{Layer, Subject};

const FLOOR: &str = "[permissions]\nallow = [\"read(./**)\", \"write(./**)\"]\n";
const ALL: &str = "[permissions]\nallow = [\"read(*)\", \"write(*)\"]\n";

/// A person's home folder, with Orrery's in it.
fn person() -> (Workspace, PathBuf) {
    let ws = Workspace::new();
    let home = ws.path(".orrery");
    std::fs::create_dir_all(home.join("skills/review")).unwrap();
    std::fs::write(home.join("credentials"), "openai=k").unwrap();
    std::fs::write(home.join("config.toml"), "").unwrap();
    (ws, home)
}

fn engine(root: &Path, home: &Path, toml: &str) -> PolicyEngine {
    PolicyEngine::new(
        PolicyBuilder::new(root)
            .homes([home.to_path_buf()])
            .layer_toml(toml, "config.toml", Layer::User, false)
            .unwrap()
            .build()
            .unwrap(),
    )
}

/// `check`'s verdict, which `explain` must share.
fn verdict(engine: &PolicyEngine, call: &PendingCall, who: &Subject) -> Verdict {
    let explained = engine.explain(call, who).verdict;
    assert_eq!(
        engine.check(call, who, &wide_scope()).verdict(),
        explained,
        "{call:?}"
    );
    explained
}

fn read(engine: &PolicyEngine, path: impl AsRef<Path>) -> Verdict {
    let call = PendingCall::read(path.as_ref().display().to_string());
    verdict(engine, &call, &Subject::Agent)
}

fn write(engine: &PolicyEngine, path: impl AsRef<Path>) -> Verdict {
    let call = PendingCall::write(path.as_ref().display().to_string());
    verdict(engine, &call, &Subject::Agent)
}

/// The agent is told to read what its commands printed, so it can, wherever that is kept
/// (decision 0206): only its own, only to read, and a rule that matches still decides.
#[test]
fn the_sessions_own_output_is_readable_wherever_it_is() {
    let (_ws, home) = person();
    let project = Workspace::new();
    // Closed: neither `output` nor a node's workspaces.
    let state = home.join("node/state");
    for dir in ["output/one", "output/two", "output/one-more"] {
        std::fs::create_dir_all(state.join(dir)).unwrap();
        std::fs::write(state.join(dir).join("c.txt"), "x").unwrap();
    }
    let own = |engine: &PolicyEngine| {
        engine.set_own_output([(state.clone(), PathBuf::from("output/one"))]);
    };
    let floor = engine(project.root(), &home, FLOOR);
    let kept = state.join("output/one/c.txt");
    assert_eq!(read(&floor, &kept), Verdict::Deny, "before it is set");
    own(&floor);
    assert_eq!(read(&floor, &kept), Verdict::Allow);
    assert_eq!(write(&floor, &kept), Verdict::Deny);
    for other in [
        "output/two/c.txt",
        "output/one-more/c.txt",
        "output/one/../two/c.txt",
        "output",
    ] {
        assert_eq!(read(&floor, state.join(other)), Verdict::Deny, "{other}");
    }
    let why = floor.explain(
        &PendingCall::read(kept.display().to_string()),
        &Subject::Agent,
    );
    assert!(
        why.reason.contains("own commands printed"),
        "{}",
        why.reason
    );

    let slashed = state.display().to_string().replace('\\', "/");
    for (list, says) in [("deny", Verdict::Deny), ("ask", Verdict::Ask)] {
        let rule =
            format!("[permissions]\n{list} = [\"read({slashed}/**)\"]\nallow = [\"read(./**)\"]\n");
        let ruled = engine(project.root(), &home, &rule);
        own(&ruled);
        assert_eq!(read(&ruled, &kept), says, "a rule decides: {list}");
    }

    // A sub-agent somebody wrote rules for reads what those name, not this.
    let narrowed = engine(
        project.root(),
        &home,
        &format!("{FLOOR}[permissions.\"agent:reader\"]\nallow = [\"read(./src/**)\"]\n"),
    );
    own(&narrowed);
    let call = PendingCall::read(kept.display().to_string());
    let reader = Subject::SubAgent("reader".to_owned());
    assert!(narrowed.rules().mentions(&reader), "the rule was read");
    assert_eq!(verdict(&narrowed, &call, &reader), Verdict::Deny);
}

/// A link put in the place of the session's folder opens nothing.
#[test]
fn a_link_in_the_place_of_the_output_folder_opens_nothing() {
    use orrery_platform::{Files as _, Os};
    let (_ws, home) = person();
    let project = Workspace::new();
    let state = home.join("node/state");
    std::fs::create_dir_all(state.join("output")).unwrap();
    if Os::symlink_dir(&home, &state.join("output/one")).is_err() {
        eprintln!("skipped: this platform would not create a symlink");
        return;
    }
    let engine = engine(project.root(), &home, FLOOR);
    engine.set_own_output([(state.clone(), PathBuf::from("output/one"))]);
    assert_eq!(
        read(&engine, state.join("output/one/credentials")),
        Verdict::Deny
    );
}

#[test]
fn no_rule_opens_the_keys_or_the_settings() {
    let (ws, home) = person();
    let named = format!(
        "[permissions]\nallow = [\"read({0}/**)\", \"write({0}/**)\"]\n",
        home.display().to_string().replace('\\', "/")
    );
    for rules in [FLOOR, ALL, &named] {
        let engine = engine(ws.root(), &home, rules);
        for file in ["credentials", "config.toml", "trust.toml", "node/node.key"] {
            assert_eq!(read(&engine, home.join(file)), Verdict::Deny, "{file}");
            assert_eq!(write(&engine, home.join(file)), Verdict::Deny, "{file}");
        }
        assert_eq!(read(&engine, &home), Verdict::Deny);
    }
    let engine = engine(ws.root(), &home, FLOOR);
    let call = PendingCall::read(".orrery/credentials");
    let why = engine.explain(&call, &Subject::Agent).reason;
    assert!(why.contains("Orrery's own folder"), "{why}");
    let critic = Subject::SubAgent("critic".into());
    assert_eq!(verdict(&engine, &call, &critic), Verdict::Deny);
}

#[test]
fn the_rest_of_the_workspace_stays_open() {
    let (ws, home) = person();
    let engine = engine(ws.root(), &home, FLOOR);
    for file in [
        "src/main.rs",
        ".orrery-dev/config.toml",
        "project/.orrery/config.toml",
    ] {
        assert_eq!(read(&engine, ws.path(file)), Verdict::Allow, "{file}");
        assert_eq!(write(&engine, ws.path(file)), Verdict::Allow, "{file}");
    }
}

#[test]
fn a_nodes_workspace_is_open_and_harmless_parts_are_readable() {
    let (ws, home) = person();
    let engine = engine(ws.root(), &home, FLOOR);
    let work = home.join("node/workspaces/shop/src/a.rs");
    assert_eq!(read(&engine, &work), Verdict::Allow);
    assert_eq!(write(&engine, &work), Verdict::Allow);
    for file in [
        "AGENTS.md",
        "skills/review/SKILL.md",
        "output/s/1.txt",
        "tmp/paste/a.png",
    ] {
        assert_eq!(read(&engine, home.join(file)), Verdict::Allow, "{file}");
        assert_eq!(write(&engine, home.join(file)), Verdict::Deny, "{file}");
    }
    for file in ["skills-old/a", "tmp/a", "node/workspaces-old/a"] {
        assert_eq!(read(&engine, home.join(file)), Verdict::Deny, "{file}");
    }
}

#[test]
fn another_way_to_write_the_path_does_not_get_in() {
    let (ws, home) = person();
    let engine = engine(ws.root(), &home, FLOOR);
    for path in [
        "./src/../.orrery/credentials",
        ".orrery/skills/../credentials",
        ".orrery/node/workspaces/../../credentials",
        ".orrery/skills/nope/../../credentials",
    ] {
        assert_eq!(read(&engine, path), Verdict::Deny, "{path}");
        assert_eq!(write(&engine, path), Verdict::Deny, "{path}");
    }
    if orrery_policy::r#match::fs_is_case_insensitive() {
        assert_eq!(read(&engine, ".ORRERY/Credentials"), Verdict::Deny);
    }
}

#[test]
fn a_link_is_followed_even_after_a_missing_part() {
    use orrery_platform::{Files as _, Os};
    let (ws, home) = person();
    if Os::symlink_dir(&home, &ws.path("link")).is_err() {
        eprintln!("skipped: this platform would not create a symlink");
        return;
    }
    let engine = engine(ws.root(), &home, FLOOR);
    for path in [
        "link/config.toml",
        "link/new.toml",
        "link/nope/../config.toml",
        "link/nope/../new.toml",
        "link/a/b/../../new.toml",
    ] {
        assert_eq!(write(&engine, path), Verdict::Deny, "{path}");
    }
}

/// Not only for Orrery's folder: this used to leave any workspace on Linux and macOS.
#[test]
fn a_link_out_of_the_workspace_stays_out_after_a_missing_part() {
    use orrery_platform::{Files as _, Os};
    let (ws, other) = (Workspace::new(), Workspace::new());
    if Os::symlink_dir(other.root(), &ws.path("link")).is_err() {
        eprintln!("skipped: this platform would not create a symlink");
        return;
    }
    let engine = engine(ws.root(), &ws.path(".orrery"), FLOOR);
    assert_eq!(write(&engine, "link/nope/../new.txt"), Verdict::Deny);
    assert_eq!(write(&engine, "nope/../new.txt"), Verdict::Allow);
    assert_eq!(write(&engine, "a/b/../../src/new.txt"), Verdict::Allow);
}

/// The system follows each part in turn, so a missing part before the link hides nothing.
#[test]
fn a_link_after_a_missing_part_is_followed() {
    use orrery_platform::{Files as _, Os};
    let (ws, home) = person();
    if Os::symlink_dir(&home, &ws.path("link")).is_err() {
        eprintln!("skipped: this platform would not create a symlink");
        return;
    }
    let engine = engine(ws.root(), &home, FLOOR);
    for path in [
        "nope/../link/config.toml",
        "nope/../link/new.toml",
        "nope/../link/skills/../new.toml",
        "a/b/../../nope/../link/new.toml",
    ] {
        assert_eq!(write(&engine, path), Verdict::Deny, "{path}");
    }
}

/// A link to a file that is not there yet: writing through it would make that file.
#[test]
fn a_link_to_a_missing_file_is_where_it_points() {
    use orrery_platform::{Files as _, Os};
    let (ws, home) = person();
    if Os::symlink_dir(&home.join("trust.toml"), &ws.path("out.txt")).is_err() {
        eprintln!("skipped: this platform would not create a symlink");
        return;
    }
    Os::symlink_dir(&ws.path("round"), &ws.path("round")).unwrap();
    let engine = engine(ws.root(), &home, FLOOR);
    assert_eq!(write(&engine, "out.txt"), Verdict::Deny);
    assert_eq!(write(&engine, "nope/../out.txt"), Verdict::Deny);
    // A link to itself ends, whatever the answer.
    let _ = read(&engine, "round/x");
}

/// Outside Windows a `\` is a letter of the name, not a separator.
#[test]
fn a_backslash_in_a_name_does_not_hide_a_link() {
    use orrery_platform::{Files as _, Os};
    if std::path::MAIN_SEPARATOR == '\\' {
        return;
    }
    let (ws, home) = person();
    Os::symlink_dir(&home, &ws.path("a\\b")).unwrap();
    std::fs::write(ws.path("odd\\name.txt"), "").unwrap();
    let engine = engine(ws.root(), &home, FLOOR);
    assert_eq!(read(&engine, "a\\b/credentials"), Verdict::Deny);
    assert_eq!(write(&engine, "a\\b/new.toml"), Verdict::Deny);
    assert_eq!(read(&engine, "odd\\name.txt"), Verdict::Allow);
}

/// A deny on a link's own name holds, and so does one written with the other separator.
#[test]
fn a_deny_holds_for_the_name_as_written() {
    use orrery_platform::{Files as _, Os};
    let (ws, home) = person();
    let rules =
        "[permissions]\ndeny = [\"write(./secret/**)\"]\nallow = [\"read(*)\", \"write(*)\"]\n";
    let engine = engine(ws.root(), &home, rules);
    assert_eq!(write(&engine, "secret\\a.txt"), Verdict::Deny);
    if Os::symlink_dir(&ws.path("elsewhere"), &ws.path("secret")).is_err() {
        eprintln!("skipped: this platform would not create a symlink");
        return;
    }
    assert_eq!(write(&engine, "secret/a.txt"), Verdict::Deny);
    if std::path::MAIN_SEPARATOR == '\\' {
        let exact = format!("\\\\?\\{}", ws.path("secret\\a.txt").display());
        assert_eq!(write(&engine, exact), Verdict::Deny);
    }
    assert_eq!(write(&engine, "elsewhere/a.txt"), Verdict::Allow);
}

/// The same for an ask, and for a link reached through another link.
#[test]
fn an_ask_holds_for_a_links_own_name() {
    use orrery_platform::{Files as _, Os};
    let (ws, home) = person();
    let made = Os::symlink_dir(&ws.path("missing"), &ws.path(".env"))
        .and_then(|()| Os::symlink_dir(ws.root(), &ws.path("self")));
    if made.is_err() {
        eprintln!("skipped: this platform would not create a symlink");
        return;
    }
    for (list, wanted) in [("deny", Verdict::Deny), ("ask", Verdict::Ask)] {
        let rules =
            format!("[permissions]\n{list} = [\"write(./.env)\"]\nallow = [\"write(*)\"]\n");
        let engine = engine(ws.root(), &home, &rules);
        for path in [".env", "self/.env", "nope/../self/.env"] {
            assert_eq!(write(&engine, path), wanted, "{list} {path}");
        }
        assert_eq!(write(&engine, "missing"), Verdict::Allow);
    }
}

/// Windows drops a last space or dot, so such a name is another file than the one that is checked.
/// Only a path that starts with `\\?\` keeps it, and then it is opened with it.
#[test]
fn a_name_windows_reads_as_another_opens_nothing_or_exactly_itself() {
    use orrery_policy::r#match::real_path;
    if std::path::MAIN_SEPARATOR != '\\' {
        return;
    }
    let (ws, _) = person();
    assert_eq!(real_path("new \\x.txt", ws.root()), Path::new(""));
    let exact = PathBuf::from(format!("\\\\?\\{}", ws.path("dir.").display()));
    std::fs::create_dir(&exact).unwrap();
    std::fs::write(exact.join("f"), "in dir.").unwrap();
    let real = real_path(&exact.join("f").display().to_string(), ws.root());
    assert_eq!(std::fs::read_to_string(real).unwrap(), "in dir.");
}

/// `file::$DATA` is `file` under another name.
#[test]
fn a_stream_of_a_file_is_refused_on_windows() {
    let (ws, home) = person();
    let engine = engine(ws.root(), &home, ALL);
    let wanted = if std::path::MAIN_SEPARATOR == '\\' {
        Verdict::Deny
    } else {
        Verdict::Allow
    };
    assert_eq!(write(&engine, "new.env::$DATA"), wanted);
    assert_eq!(write(&engine, ws.path("new.env")), Verdict::Allow);
}

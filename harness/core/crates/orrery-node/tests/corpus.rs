//! The terminal corpus (decision 0166, plan 60 step B): recorded sessions of real programs, through the node's
//! screen alone (no pseudo-terminal at test time). Record: `tests/corpus/record.rs`; fixtures:
//! `tests/corpus/fixtures`; the comparison: `tests/corpus/screens.rs`; the checks: `tests/corpus/checks.rs`;
//! known gaps: `tests/corpus/gaps.rs`.

#[path = "corpus/checks.rs"]
mod checks;
#[path = "corpus/fixtures.rs"]
mod fixtures;
#[path = "corpus/gaps.rs"]
mod gaps;
#[path = "corpus/screens.rs"]
mod screens;

/// Runs `check` over every fixture; a known gap is skipped (`gaps: true`: only the gaps run, and must still fail).
fn run(name: &str, gaps: bool) {
    let check = checks::ALL.iter().find(|c| c.0 == name).expect("a check").1;
    let mut failed = Vec::new();
    let all = fixtures::all();
    assert!(
        !all.is_empty(),
        "no fixtures in tests/corpus/fixtures: record them (harness/docs/manual-testing.md)"
    );
    for fx in all {
        let gap = gaps::reason(&fx.name, name);
        if gap.is_some() != gaps {
            continue;
        }
        match (check(&fx), gap) {
            (Err(e), None) => failed.push(format!("{} (seed {}): {e}", fx.name, checks::seed(&fx))),
            (Ok(()), Some(why)) => failed.push(format!(
                "{}: passes now: take it off gaps.rs ({why})",
                fx.name
            )),
            _ => {}
        }
    }
    assert!(failed.is_empty(), "{name}:\n{}", failed.join("\n\n"));
}

#[test]
fn straight() {
    run("straight", false);
}
#[test]
fn cuts() {
    run("cuts", false);
}
#[test]
fn snapshot() {
    run("snapshot", false);
}
#[test]
fn resync() {
    run("resync", false);
}
#[test]
fn size() {
    run("size", false);
}
#[test]
fn title() {
    run("title", false);
}
#[test]
fn mid_sequence() {
    run("mid_sequence", false);
}
#[test]
fn scrollback() {
    run("scrollback", false);
}

#[test]
#[ignore = "the known gaps in tests/corpus/gaps.rs: each still fails"]
fn known_gaps() {
    for (name, _) in checks::ALL {
        run(name, true);
    }
}

/// No fixture carries this machine's user, home folder or computer name.
#[test]
fn no_personal_names() {
    let home = |v: &str| {
        std::env::var_os(v).and_then(|p| {
            Some(
                std::path::Path::new(&p)
                    .file_name()?
                    .to_string_lossy()
                    .into_owned(),
            )
        })
    };
    let names: Vec<String> = ["USERNAME", "USER", "COMPUTERNAME", "USERDOMAIN"]
        .iter()
        .filter_map(|v| std::env::var(v).ok())
        .chain(home("USERPROFILE"))
        .chain(home("HOME"))
        .filter(|n| n.len() >= 3)
        .collect();
    for fx in fixtures::all() {
        for name in &names {
            let hit = fx
                .bytes
                .windows(name.len())
                .any(|w| w.eq_ignore_ascii_case(name.as_bytes()));
            assert!(
                !hit,
                "{} carries a personal name: record it again (the recorder scrubs it)",
                fx.name
            );
        }
    }
}

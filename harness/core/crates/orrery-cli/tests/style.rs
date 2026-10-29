//! Colour never reaches something that is being parsed.
//!
//! # Why this is a test and not a convention
//!
//! When the styling went in, `--json` was clean — but only because the json
//! branches happened not to call `style`. That is true until the first person
//! adds a coloured word to one, and then it is true for nobody: an escape
//! sequence in the middle of a JSON line is a parse error, and the person who
//! finds out is downstream of a pipeline that used to work.
//!
//! `main` now latches the decision before anything writes, and these drive the
//! **built binary** to prove it stayed latched.

use std::process::{Command, Output};

/// The byte that starts every escape sequence. If none of these reach stdout,
/// nothing was painted.
/// The shipped extensions folder, next to this test binary (`orrery` finds none beside itself).
fn shipped() -> std::path::PathBuf {
    std::path::Path::new(env!("CARGO_BIN_EXE_orrery")).with_file_name("extensions")
}

const ESC: u8 = 0x1b;

fn orrery(args: &[&str], env: &[(&str, &str)]) -> Output {
    let mut cmd = Command::new(env!("CARGO_BIN_EXE_orrery"));
    cmd.env("ORRERY_SHIPPED_DIR", shipped());
    cmd.args(args);
    // A test harness is not a terminal, so colour is off by default. Force it
    // on: that is the only way to prove the *other* rules still turn it off.
    cmd.env("CLICOLOR_FORCE", "1");
    for (k, v) in env {
        cmd.env(k, v);
    }
    cmd.output().expect("the orrery binary runs")
}

#[test]
fn json_output_is_never_painted_even_when_colour_is_forced() {
    let out = orrery(&["--json", "session", "list"], &[]);
    assert!(
        !out.stdout.contains(&ESC),
        "an escape byte reached `--json` stdout, which is a parse error for \
         whoever is reading it: {}",
        String::from_utf8_lossy(&out.stdout)
    );
}

/// `--ui json` is the same request spelled differently, and was the spelling
/// most likely to be forgotten.
#[test]
fn ui_json_is_never_painted_either() {
    let out = orrery(&["--ui", "json", "session", "list"], &[]);
    assert!(
        !out.stdout.contains(&ESC),
        "`--ui json` is `--json`: {}",
        String::from_utf8_lossy(&out.stdout)
    );
}

/// The convention, and it outranks everything — including `CLICOLOR_FORCE`,
/// which this test sets. Somebody who exported `NO_COLOR` meant it.
#[test]
fn no_color_wins_over_a_forced_colour() {
    let out = orrery(&["--help"], &[("NO_COLOR", "1")]);
    assert!(
        !out.stdout.contains(&ESC),
        "NO_COLOR must beat CLICOLOR_FORCE: {}",
        String::from_utf8_lossy(&out.stdout)
    );
}

/// The other half: with colour forced and nothing suppressing it, a diagnostic
/// really is painted. Without this the three tests above would pass on a binary
/// that had simply lost the ability to colour anything.
#[test]
fn a_diagnostic_is_painted_when_nothing_forbids_it() {
    // An unknown provider fails before any session is built, so this needs no
    // workspace, no model and no network.
    let out = orrery(
        &["--provider", "definitely-not-a-provider", "run", "-p", "x"],
        &[],
    );
    assert!(
        out.stderr.contains(&ESC),
        "colour was forced and the failure came out plain, so the styling is \
         not reaching diagnostics at all: {}",
        String::from_utf8_lossy(&out.stderr)
    );
}

//! `orrery machine add|list|remove` (decision 0146 §5): the other computers
//! the desktop app reaches over SSH, as `[machines.<name>] ssh` in the person's
//! `config-ade.toml`. Writing the key by hand does the same (decision 0003).
//!
//! `add` first checks that `ssh <address> orrery --version` answers, using
//! the person's own SSH config and keys, and says the fix when it does not.
//!
//! # Limits
//!
//! - The check runs `ssh` with `BatchMode=yes`: a machine that asks for a
//!   password fails it; set up a key, or save it with `--no-check`.
//! - It waits up to 10 seconds for the connection.
//! - A machine joined to a relay is refused (decision 0161 §2), `--no-check`
//!   or not, whenever it answers; an `orrery` there too old to say `joined`
//!   in `node status --json` is let through.
//! - `add` and `remove` write the person's file (`~/.orrery/config-ade.toml`)
//!   only; a machine in a workspace's file is edited there.

use std::path::Path;
use std::process::Stdio;

use orrery_config::ade;

use crate::args::{Cli, MachineCommand};
use crate::exit::{Exit, fail, fail_with};
use crate::style::{self, Report};

/// Run `orrery machine <command>`.
pub fn dispatch(cli: &Cli, command: &MachineCommand) -> ! {
    match command {
        MachineCommand::Add {
            name,
            ssh,
            no_check,
        } => add(name, ssh, *no_check),
        MachineCommand::List => list(cli),
        MachineCommand::Remove { name } => remove(cli, name),
    }
}

/// Whether `name` can be a machine's name: letters, digits, `-` and `_`.
#[must_use]
pub fn is_name(name: &str) -> bool {
    !name.is_empty()
        && name
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
}

/// The person's `config-ade.toml`, or the failure that says what to set.
pub(crate) fn user_file() -> std::path::PathBuf {
    ade::user_path().unwrap_or_else(|| {
        fail(
            Exit::Usage,
            "no home directory to keep config-ade.toml in: set HOME or USERPROFILE",
        )
    })
}

fn add(name: &str, ssh: &str, no_check: bool) -> ! {
    if !is_name(name) {
        fail_with(
            Exit::Usage,
            &Report::failure(format!("`{name}` is not a machine name"))
                .note("a name is letters, digits, `-` and `_`")
                .step("for example", format!("orrery machine add box {ssh}")),
        );
    }
    if ssh.trim().is_empty() || ssh.starts_with('-') {
        fail_with(
            Exit::Usage,
            &Report::failure(format!("`{ssh}` is not an SSH address")).step(
                "give what `ssh` takes",
                format!("orrery machine add {name} me@{name}"),
            ),
        );
    }
    match check(name, ssh) {
        Ok(()) => {
            if let Err(report) = not_joined(name, ssh) {
                fail_with(Exit::Usage, &report);
            }
        }
        Err(report) if !no_check => fail_with(Exit::Usage, &report),
        // `--no-check` saves a machine it could not ask; one that answers is
        // still asked whether it joined a relay (decision 0161 §2).
        Err(_) => {}
    }
    let file = user_file();
    if let Err(e) = ade::set_machine(&file, name, ssh) {
        fail(Exit::Usage, e.to_string());
    }
    println!(
        "{} {} {} {}",
        style::good("added"),
        style::id(name),
        style::quiet("as"),
        style::id(ssh)
    );
    println!("{}", style::quiet(&format!("in {}", file.display())));
    Exit::Ok.exit()
}

/// Whether `ssh <address> orrery --version` answers, or what to do.
/// Whether `orrery --version`'s output names Orrery. Its first line is
/// `orrery <version>`; a fresh install prints setup hints after it, so the
/// last line is not the one to read.
fn answers_orrery(stdout: &[u8]) -> bool {
    String::from_utf8_lossy(stdout)
        .lines()
        .any(|l| l.trim_start().starts_with("orrery "))
}

/// `ssh <address> <command…>`, with no prompt and a 10 s connect timeout.
fn over_ssh(ssh: &str, command: &[&str]) -> std::io::Result<std::process::Output> {
    orrery_ext_api::proc::command("ssh")
        .args(["-o", "BatchMode=yes", "-o", "ConnectTimeout=10", "--", ssh])
        .args(command)
        .stdin(Stdio::null())
        .output()
}

/// What carries a connection to the node behind `address`: `ssh <address> orrery node --stdio`, as the desktop app runs
/// it, with no terminal and no prompt.
///
/// # Errors
///
/// `address` is none, or reads as an option of `ssh`.
pub(crate) fn ssh_line(address: &str) -> Result<std::process::Command, String> {
    let address = address.trim();
    if address.is_empty() || address.starts_with('-') {
        return Err(format!(
            "`{address}` is not an SSH address: write one such as `me@box`"
        ));
    }
    let mut line = orrery_ext_api::proc::command("ssh");
    line.args(["-T", "-o", "BatchMode=yes", "-o", "ConnectTimeout=10", "--"])
        .args([address, "orrery", "node", "--stdio"]);
    Ok(line)
}

/// The relay and the machine name `orrery node status --json` says this
/// home joined as; `None` when it did not, or the output is not that JSON.
fn joined(stdout: &[u8]) -> Option<(String, String)> {
    let status: serde_json::Value = String::from_utf8_lossy(stdout)
        .lines()
        .find_map(|l| serde_json::from_str(l.trim()).ok())?;
    let joined = status.get("joined")?;
    Some((
        joined["relay"].as_str()?.to_owned(),
        joined["machine"].as_str().unwrap_or("?").to_owned(),
    ))
}

/// Refuse a machine joined to a relay (decision 0161 §2): why, and the two
/// ways on. A status that cannot be read lets it through.
fn not_joined(name: &str, ssh: &str) -> Result<(), Report> {
    let Some((relay, machine)) = over_ssh(ssh, &["orrery", "node", "status", "--json"])
        .ok()
        .and_then(|out| joined(&out.stdout))
    else {
        return Ok(());
    };
    Err(Report::failure(format!(
        "`{ssh}` is joined to the relay {relay} as `{machine}`: a machine is reached over SSH or through the relay, never both"
    ))
    .step(
        "sign in here: it is listed with its agents",
        format!("orrery login {relay}"),
    )
    .step(
        "or leave the relay there, then add it over SSH",
        format!("ssh {ssh} orrery node leave && orrery machine add {name} {ssh}"),
    ))
}

fn check(name: &str, ssh: &str) -> Result<(), Report> {
    let skip = format!("orrery machine add {name} {ssh} --no-check");
    let out = over_ssh(ssh, &["orrery", "--version"]);
    let out = match out {
        Ok(out) => out,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
            return Err(Report::failure("`ssh` is not installed on this machine")
                .note("the desktop app reaches other machines with your own SSH client")
                .step(
                    "install OpenSSH's client, then try again",
                    format!("orrery machine add {name} {ssh}"),
                )
                .step("or save it without the check", skip));
        }
        Err(e) => {
            return Err(Report::failure(format!("`ssh` did not start: {e}"))
                .step("save it without the check", skip));
        }
    };
    let said = |b: &[u8]| {
        String::from_utf8_lossy(b)
            .lines()
            .rev()
            .find(|l| !l.trim().is_empty())
            .unwrap_or_default()
            .trim()
            .to_owned()
    };
    if out.status.success() && answers_orrery(&out.stdout) {
        return Ok(());
    }
    let why = said(&out.stderr);
    // 255 is ssh's own failure; anything else came from the far side.
    if out.status.code() == Some(255) {
        return Err(Report::failure(format!("ssh could not reach `{ssh}`"))
            .note(if why.is_empty() {
                "ssh said nothing".to_owned()
            } else {
                why
            })
            .step(
                "check it works by hand, with a key (no password prompt)",
                format!("ssh {ssh}"),
            )
            .step("or save it without the check", skip));
    }
    Err(Report::failure(format!("`orrery` does not run on `{ssh}`"))
        .note(if why.is_empty() {
            "it answered nothing".to_owned()
        } else {
            why
        })
        .step("install Orrery there, on its PATH", "https://getorrery.dev")
        .step("or save it without the check", skip))
}

fn list(cli: &Cli) -> ! {
    let workspace = cli.workspace.as_deref();
    let config =
        ade::AdeConfig::load(workspace).unwrap_or_else(|e| fail(Exit::Usage, e.to_string()));
    if cli.json {
        let rows: Vec<_> = config
            .machines
            .iter()
            .map(|(name, m)| serde_json::json!({ "name": name, "ssh": m.ssh }))
            .collect();
        println!("{}", serde_json::Value::Array(rows));
        Exit::Ok.exit()
    }
    if config.machines.is_empty() {
        println!("{}", style::quiet("no machines yet: only this one"));
        println!(
            "{}",
            Report::success("add one the desktop app reaches over SSH")
                .step("add", "orrery machine add box me@box")
                .render()
                .trim_end()
        );
        Exit::Ok.exit()
    }
    let width = config.machines.keys().map(String::len).max().unwrap_or(0);
    for (name, m) in &config.machines {
        println!("{}  {}", style::id(&format!("{name:<width$}")), m.ssh);
    }
    Exit::Ok.exit()
}

fn remove(cli: &Cli, name: &str) -> ! {
    let file = user_file();
    match ade::remove_machine(&file, name) {
        Ok(true) => {
            println!("{} {}", style::good("removed"), style::id(name));
            Exit::Ok.exit()
        }
        Ok(false) => {
            let in_workspace = cli
                .workspace
                .as_deref()
                .map(ade::workspace_path)
                .filter(|p| in_file(p, name));
            let report = match in_workspace {
                Some(p) => Report::failure(format!(
                    "`{name}` is set in the workspace's file, not yours"
                ))
                .note(format!("remove [machines.{name}] from {}", p.display())),
                None => Report::failure(format!("there is no machine `{name}`"))
                    .step("see the machines", "orrery machine list"),
            };
            fail_with(Exit::Usage, &report)
        }
        Err(e) => fail(Exit::Usage, e.to_string()),
    }
}

fn in_file(path: &Path, name: &str) -> bool {
    ade::AdeConfig::read(path).is_ok_and(|c| c.machines.contains_key(name))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_name_is_letters_digits_dashes() {
        assert!(is_name("box") && is_name("lab-2") && is_name("my_box"));
        assert!(!is_name("") && !is_name("a.b") && !is_name("a b") && !is_name("a:b"));
    }

    #[test]
    fn the_version_line_counts_wherever_the_hints_go() {
        assert!(super::answers_orrery(
            b"orrery 0.5.0
  providers          orrery providers
  add one  orrery install <source>
"
        ));
        assert!(super::answers_orrery(
            b"orrery 0.5.0
"
        ));
        assert!(!super::answers_orrery(
            b"bash: orrery: command not found
"
        ));
        assert!(!super::answers_orrery(b""));
    }

    #[test]
    fn a_joined_status_names_the_relay_and_the_machine() {
        let out = br#"{"running":true,"sessions":[],"joined":{"relay":"https://relay.example","machine":"box"}}
"#;
        assert_eq!(
            super::joined(out),
            Some(("https://relay.example".into(), "box".into()))
        );
        assert_eq!(super::joined(br#"{"running":false,"sessions":[]}"#), None);
        assert_eq!(super::joined(b"bash: orrery: command not found"), None);
        assert_eq!(super::joined(b""), None);
    }
}

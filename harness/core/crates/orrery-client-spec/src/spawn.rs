//! Starting a described client: expand two placeholders, then argv.

use std::process::{Child, Command, Stdio};

use crate::spec::ClientSpec;

/// A described client would not start.
#[derive(Debug, thiserror::Error)]
pub enum ClientError {
    /// The probe did not run, so the program is not installed.
    #[error(
        "`{program}` is not installed, so this client cannot start \
         (the check was `{}`)", probe.join(" ")
    )]
    MissingProgram {
        /// The program the table named.
        program: String,
        /// The argv that was supposed to prove it exists.
        probe: Vec<String>,
    },
    /// The program is there and refused to start anyway.
    #[error("could not start the client: {0}")]
    Spawn(#[source] std::io::Error),
}

/// Substitute `{endpoint}` and `{session}`, and **nothing else**.
///
/// One pass, left to right. Any other `{…}` is copied through verbatim, braces
/// included, so a client whose arguments contain JSON keeps them; an unclosed
/// `{` is literal too. Because it is one pass, a substituted value that happens
/// to contain `{session}` is not expanded again — an endpoint cannot smuggle a
/// second placeholder in.
///
/// This is the entire expansion language on purpose. There is no `$VAR`, no
/// `~`, no command substitution and no shell anywhere in this crate.
#[must_use]
pub fn expand(template: &str, endpoint: &str, session: &str) -> String {
    let mut out = String::with_capacity(template.len());
    let mut rest = template;
    while let Some(open) = rest.find('{') {
        out.push_str(&rest[..open]);
        let after = &rest[open + 1..];
        match after.find('}') {
            Some(close) => {
                match &after[..close] {
                    "endpoint" => out.push_str(endpoint),
                    "session" => out.push_str(session),
                    other => {
                        out.push('{');
                        out.push_str(other);
                        out.push('}');
                    }
                }
                rest = &after[close + 1..];
            }
            // No closing brace: the rest is literal, brace and all.
            None => {
                out.push('{');
                out.push_str(after);
                return out;
            }
        }
    }
    out.push_str(rest);
    out
}

/// Run a spec's probe, and nothing else.
///
/// Separate from [`spawn`] so a caller can find out that the program is missing
/// **before** it builds anything: a person who asked for a client their machine
/// cannot run should get one sentence, not a session that starts and then has
/// nothing to draw it. [`spawn`] calls this first, so a caller that does not
/// care can ignore it.
///
/// # Errors
///
/// [`ClientError::MissingProgram`] when the probe does not run or answers
/// non-zero. A spec with no probe declares nothing to check, and passes.
pub fn probe(spec: &ClientSpec) -> Result<(), ClientError> {
    let Some((program, args)) = spec.probe.split_first() else {
        return Ok(());
    };
    let ok = Command::new(program)
        .args(args)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()
        .is_ok_and(|s| s.success());
    if ok {
        Ok(())
    } else {
        Err(ClientError::MissingProgram {
            program: spec.command.clone(),
            probe: spec.probe.clone(),
        })
    }
}

/// Start a client against an endpoint and a session.
///
/// The probe runs first when the table declares one, with all three streams on
/// null: it exists to turn "no such file or directory" into a sentence naming
/// the program.
///
/// # Errors
///
/// [`ClientError::MissingProgram`] when the probe does not run or answers
/// non-zero, and [`ClientError::Spawn`] when the client itself will not start.
pub fn spawn(spec: &ClientSpec, endpoint: &str, session: &str) -> Result<Child, ClientError> {
    probe(spec)?;
    let launch = spec.resolve(endpoint, session);
    let mut command = Command::new(&launch.program);
    command.args(&launch.args);
    for (key, value) in &launch.env {
        command.env(key, value);
    }
    if let Some(dir) = &launch.cwd {
        command.current_dir(dir);
    }
    command.spawn().map_err(ClientError::Spawn)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The two placeholders, and only the two.
    #[test]
    fn expands_the_endpoint_and_the_session() {
        assert_eq!(expand("{endpoint}", "pipe://x", "s1"), "pipe://x");
        assert_eq!(expand("--at={session}!", "pipe://x", "s1"), "--at=s1!");
        assert_eq!(
            expand("{endpoint}/{session}", "pipe://x", "s1"),
            "pipe://x/s1"
        );
    }

    /// Everything else is text. This is the security property, not a nicety:
    /// argv is not a shell, and no third syntax sneaks in through a template.
    #[test]
    fn nothing_else_expands() {
        for template in [
            "$HOME",
            "${HOME}",
            "%PATH%",
            "$(rm -rf /)",
            "`id`",
            "{root}",
            "{entry}",
            "{ENDPOINT}",
            "{",
            "}{",
            r#"{"json":true}"#,
        ] {
            assert_eq!(
                expand(template, "pipe://x", "s1"),
                template,
                "`{template}` must survive expansion untouched"
            );
        }
    }

    /// A substituted value is not rescanned, so an endpoint cannot carry a
    /// placeholder of its own.
    #[test]
    fn expansion_is_one_pass() {
        assert_eq!(expand("{endpoint}", "{session}", "secret"), "{session}");
    }

    /// The two variables are exported whatever the table said, and a table that
    /// tries to set them does not win.
    #[test]
    fn the_endpoint_is_always_exported() {
        let spec = ClientSpec {
            id: "acme".into(),
            command: "acme-client".into(),
            env: [("ORRERY_ENDPOINT".to_owned(), "nonsense".to_owned())]
                .into_iter()
                .collect(),
            ..ClientSpec::default()
        };
        let launch = spec.resolve("pipe://real", "s7");
        assert_eq!(launch.env["ORRERY_ENDPOINT"], "pipe://real");
        assert_eq!(launch.env["ORRERY_SESSION"], "s7");
    }

    /// A shell metacharacter is one argument, not a second command.
    #[test]
    fn an_argument_is_never_a_command() {
        let spec = ClientSpec {
            id: "acme".into(),
            command: "acme-client".into(),
            args: vec!["{endpoint}".into(), "; rm -rf / #".into()],
            ..ClientSpec::default()
        };
        let launch = spec.resolve("pipe://x", "s1");
        assert_eq!(launch.args, vec!["pipe://x", "; rm -rf / #"]);
    }

    /// A spec that declares no probe has nothing to check.
    #[test]
    fn no_probe_is_not_a_failure() {
        let spec = ClientSpec {
            id: "acme".into(),
            command: "acme-client".into(),
            ..ClientSpec::default()
        };
        assert!(probe(&spec).is_ok());
    }

    /// A probe that cannot run names the program instead of the errno.
    #[test]
    fn a_failed_probe_names_the_program() {
        let spec = ClientSpec {
            id: "acme".into(),
            command: "acme-client".into(),
            probe: vec!["orrery-no-such-program-anywhere".into(), "--version".into()],
            ..ClientSpec::default()
        };
        let err = spawn(&spec, "pipe://x", "s1").expect_err("there is no such program");
        assert!(
            matches!(&err, ClientError::MissingProgram { program, .. } if program == "acme-client"),
            "{err}"
        );
        assert!(err.to_string().contains("acme-client"), "{err}");
    }

    /// With no probe, a missing program is still an error rather than a panic.
    #[test]
    fn a_missing_program_without_a_probe_is_a_spawn_error() {
        let spec = ClientSpec {
            id: "acme".into(),
            command: "orrery-no-such-program-anywhere".into(),
            ..ClientSpec::default()
        };
        let err = spawn(&spec, "pipe://x", "s1").expect_err("there is no such program");
        assert!(matches!(err, ClientError::Spawn(_)), "{err}");
    }
}

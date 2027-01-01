//! The key of an account whose agent's sign-in does not move with its folder. [`get`] is the one place that gets it: at
//! each start of a session on that account, and when one is added.
//!
//! A command runs without a shell, in the empty folder of a question to an agent and without `ORRERY_*`, for [`LIMIT`] at
//! most. Nothing is kept between two starts. Why there is no key is said with the first line of the program's error output,
//! masked; its standard output never is, since it may hold the key.
//!
//! Limits: a variable is read as it was when the app started. On Windows a command is a program or a `.cmd`, never a
//! built-in of a shell.

use std::fmt;
use std::io::ErrorKind;
use std::path::Path;
use std::time::Duration;

use orrery_config::ade::Key;
use orrery_ext_api::proc::tokio_command;
use orrery_proto::terminal::{ACCOUNT_KEY_MAX, account_key, plain_line};
use parking_lot::Mutex;

use crate::agent_ask::{self, End};
use crate::extensions;

/// How long a command may take. The tests shorten it.
pub static LIMIT: Mutex<Duration> = Mutex::new(Duration::from_secs(10));
/// The longest line of a program's own that is shown, in characters.
const SAID_MAX: usize = 300;

/// A key. It has no `Serialize` and prints nothing of itself.
#[derive(PartialEq, Eq)]
pub(crate) struct Secret(String);

impl Secret {
    fn read(text: &[u8]) -> Option<Self> {
        let text = std::str::from_utf8(text).ok()?;
        let line = text.strip_suffix('\n').unwrap_or(text);
        let line = line.strip_suffix('\r').unwrap_or(line);
        account_key(line).then(|| Self(line.to_owned()))
    }

    /// The key itself, for the one who starts the agent.
    pub(crate) fn expose(&self) -> &str {
        &self.0
    }
}

impl fmt::Debug for Secret {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("Secret")
    }
}

/// Why there is no key.
#[derive(Debug)]
pub(crate) enum No {
    /// Its command did not start. Its first word may be a key somebody pasted: where a person types, say this without it.
    Start(String),
    Said(String),
}

impl fmt::Display for No {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let (Self::Start(why) | Self::Said(why)) = self;
        f.write_str(why)
    }
}

/// The key `key` names, now. `own`: the variable its agent reads, which is the usual account's and no source.
pub(crate) async fn get(key: &Key, own: &str) -> Result<Secret, No> {
    match key {
        Key::Variable(name) => variable(name, own).map_err(No::Said),
        Key::Command(words) => command(words).await,
        Key::Wrong => Err(No::Said("its `key` says no source".to_owned())),
    }
}

fn variable(name: &str, own: &str) -> Result<Secret, String> {
    if name.eq_ignore_ascii_case(own) {
        return Err(format!(
            "${name} is what your usual account uses: put this key in a variable of another name"
        ));
    }
    let value = std::env::var_os(name).filter(|v| !v.is_empty());
    let value = value.ok_or_else(|| {
        format!("${name} is not set, or is empty: set it, then close Orrery and open it again")
    })?;
    Secret::read(value.to_string_lossy().as_bytes())
        .ok_or_else(|| format!("${name} holds no key: {}", shape()))
}

fn shape() -> String {
    format!("a key is one line of 1 to {ACCOUNT_KEY_MAX} plain characters with no space")
}

async fn command(words: &[String]) -> Result<Secret, No> {
    let Some((first, args)) = words.split_first() else {
        return Err(No::Said("its `key` is an empty command".to_owned()));
    };
    let name = Path::new(first).file_name().unwrap_or_default();
    let name = plain_line(&name.to_string_lossy(), 60).unwrap_or_default();
    let said = |why: String| No::Said(format!("`{name}` {why}"));
    let home = orrery_config::layer::user_dir()
        .ok_or_else(|| No::Said("no Orrery home was found".to_owned()))?;
    let cwd = agent_ask::empty_folder(&home)
        .map_err(|e| said(format!("has no folder to run in: {e}")))?;

    let mut cmd = tokio_command(extensions::on_path(first));
    agent_ask::without_ours(&mut cmd);
    cmd.args(args).current_dir(cwd);
    let limit = *LIMIT.lock();
    let mut quits = agent_ask::ENDED.subscribe();
    let out = match agent_ask::run(cmd, Vec::new(), limit, &mut quits).await {
        Ok(out) => out,
        Err(End::Start(e)) if e.kind() == ErrorKind::NotFound => {
            return Err(No::Start(format!("`{name}` was not found")));
        }
        Err(End::Start(e)) => return Err(No::Start(format!("`{name}` did not start: {e}"))),
        Err(End::Io(e)) => return Err(said(format!("could not be read: {e}"))),
        Err(End::Timeout) => {
            let seconds = limit.as_secs();
            return Err(said(format!("did not answer in {seconds} s and was ended")));
        }
        Err(End::TooMuch) => return Err(said(format!("said too much: {}", shape()))),
        Err(End::Quit) => return Err(said("was ended: the app quits".to_owned())),
    };
    let own = first_line(&out.err).map_or_else(String::new, |line| format!(": {line}"));
    if !out.ok {
        return Err(said(format!("ended with an error{own}")));
    }
    Secret::read(&out.out).ok_or_else(|| {
        if out.out.trim_ascii().is_empty() {
            said(format!("printed nothing{own}"))
        } else {
            said(format!("printed no key, as {}{own}", shape()))
        }
    })
}

/// The first line a program said on its error output, with no secret of a known shape and no full stop.
fn first_line(err: &[u8]) -> Option<String> {
    let text = crate::log::mask(&String::from_utf8_lossy(err));
    let line = text.lines().find_map(|l| plain_line(l, SAID_MAX))?;
    Some(line.trim_end_matches('.').to_owned())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_key_is_one_plain_line_and_is_never_printed() {
        for text in ["planted", "planted\n", "planted\r\n"] {
            let key = Secret::read(text.as_bytes()).unwrap();
            assert_eq!(key.expose(), "planted");
            assert!(!format!("{key:?}").contains("planted"));
        }
        for text in ["", "\n", "a\n\n", "a\nb", "a b", "a ", "clé"] {
            assert!(Secret::read(text.as_bytes()).is_none(), "{text:?}");
        }
        assert!(Secret::read(&[0xff]).is_none());
    }
}

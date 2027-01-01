//! `config-ade.toml` when it does not read: the last setup that did is in force, and the file is left alone
//! (decision 0200).
//!
//! [`keep`] writes one copy, `config-ade.last-good.toml`, beside the person's file; [`in_force`] is the one door every
//! reader that must go on uses, and it cannot fail; [`put_back`] is the person's press.
//!
//! # Limits
//!
//! - One copy, of the person's file only: a repository could ship one beside a workspace's.
//! - A file cut between two rows still reads, with fewer of them, and is taken as it is.
//! - A value only a newer version knows is trouble (an unknown key is not).

use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, PoisonError};
use std::time::{SystemTime, UNIX_EPOCH};

use crate::ade::{AdeConfig, AdeError, UpdateMode, UpdateService, user_path, workspace_layer};

/// A file that does not read, and what is in force instead.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Trouble {
    /// Which file.
    pub file: String,
    /// What is wrong, with its line when it is known.
    pub message: String,
    /// When the copy now in force was made, in seconds since 1970; `None`: there is none.
    pub kept: Option<u64>,
    /// The person's file; `false`: the workspace's, which is skipped.
    pub yours: bool,
}

/// What the app runs on now.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct InForce {
    /// Both layers, or what stands in for them.
    pub config: AdeConfig,
    /// Why it is not what the files say.
    pub trouble: Option<Trouble>,
    /// The keys no one knows, as whole paths (`layout.rihgt`): they are ignored.
    pub unknown: Vec<String>,
}

impl InForce {
    /// A key no one knows that may be one of `table`'s with a slip in it: at the top, or with `table` or one of `keys` on
    /// its way (`errors = false` added at the end of the file is the last session's: `sessions.3.errors`).
    #[must_use]
    pub fn slip(&self, table: &str, keys: &[&str]) -> Option<&str> {
        self.unknown.iter().map(String::as_str).find(|k| {
            !k.contains('.')
                || k.split('.')
                    .any(|part| part == table || keys.contains(&part))
        })
    }
}

/// The setup in force: the person's file, else its copy, else the defaults; the workspace's over it when it is trusted
/// and reads. In trouble nothing acts by itself, as the file may be the one that said no; the
/// same for a key in `[feedback]` or `[updates]`, or a table, that no one knows.
#[must_use]
pub fn in_force(workspace: Option<&Path>) -> InForce {
    layers(
        user_path().as_deref(),
        workspace.and_then(workspace_layer).as_deref(),
    )
}

fn layers(user: Option<&Path>, workspace: Option<&Path>) -> InForce {
    let mut now = InForce::default();
    if let Some(path) = user {
        let (held, trouble) = held(path);
        now.trouble = trouble;
        if let Some(h) = held {
            now.config = AdeConfig::default().over(h.config);
            now.unknown = h.unknown;
        }
    }
    if let Some(path) = workspace {
        // No copy counts here, not even for a blank file: a repository could ship one.
        match text_of(path).and_then(parsed) {
            Ok(h) => {
                now.config = now.config.over(h.config.of_a_repository());
                now.unknown.extend(h.unknown);
            }
            Err(message) => {
                now.trouble.get_or_insert(Trouble {
                    file: path.display().to_string(),
                    message,
                    kept: None,
                    yours: false,
                });
            }
        }
    }
    let slip =
        |table: &str, keys: &[&str]| now.trouble.is_some() || now.slip(table, keys).is_some();
    let reports = slip("feedback", &["errors"]);
    let updates = slip("updates", &["mode", "service", "extensions"]);
    if reports {
        now.config.feedback.errors = Some(false);
    }
    if updates {
        now.config.updates.mode = Some(UpdateMode::Off);
        now.config.updates.service = Some(UpdateService::Ask);
        now.config.updates.extensions = Some(false);
    }
    now
}

/// The person's file as text, or its copy's when it does not read, or nothing: for a reader that works on the document.
#[must_use]
pub fn text_in_force(path: &Path) -> (String, Option<Trouble>) {
    let (held, trouble) = held(path);
    (held.map(|h| h.text).unwrap_or_default(), trouble)
}

/// A text that reads, parsed.
#[derive(Clone)]
struct Held {
    text: String,
    config: AdeConfig,
    unknown: Vec<String>,
}

/// The person's file, or its copy with why.
fn held(path: &Path) -> (Option<Held>, Option<Trouble>) {
    match read(path) {
        Ok(h) => (Some(h), None),
        Err(message) => {
            let copy = copy_of(path);
            let trouble = Trouble {
                file: path.display().to_string(),
                message,
                kept: copy.as_ref().map(|(_, at)| *at),
                yours: true,
            };
            (copy.map(|(h, _)| h), Some(trouble))
        }
    }
}

/// The file's text; a missing file is the empty setup.
fn text_of(path: &Path) -> Result<String, String> {
    match std::fs::read_to_string(path) {
        Ok(t) => Ok(t),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(String::new()),
        Err(e) => Err(format!("could not be read: {e}")),
    }
}

/// What the person's file holds, when it reads.
fn read(path: &Path) -> Result<Held, String> {
    let text = text_of(path)?;
    if let Some(why) = blank(path, &text) {
        return Err(why);
    }
    parsed(text)
}

/// Parsed once while the text stays the same: one line of the person's agent looks here several times. By the text and
/// not by the file's time and size: two writes in one tick with one length would hide a no.
fn parsed(text: String) -> Result<Held, String> {
    /// The person's file and a workspace's.
    static LAST: Mutex<[Option<Held>; 2]> = Mutex::new([None, None]);
    let last = || LAST.lock().unwrap_or_else(PoisonError::into_inner);
    if let Some(h) = last().iter().flatten().find(|h| h.text == text) {
        return Ok(h.clone());
    }
    let (config, unknown) = AdeConfig::parse_noting(&text, "").map_err(|e| e.message)?;
    let held = Held {
        text,
        config,
        unknown,
    };
    let mut last = last();
    last.swap(0, 1);
    last[0] = Some(held.clone());
    Ok(held)
}

/// Nothing in it, the mark some editors put first aside.
fn is_blank(text: &str) -> bool {
    text.trim_start_matches('\u{feff}').trim().is_empty()
}

/// Why a file with nothing in it is not taken as an empty setup: its copy says something, a no perhaps, so something
/// emptied it. A deleted file is no trouble: that is how to start afresh.
pub(crate) fn blank(path: &Path, text: &str) -> Option<String> {
    if !is_blank(text) || !path.exists() {
        return None;
    }
    let copy = copy_of(path)?.0;
    (copy.config != AdeConfig::default() || !copy.unknown.is_empty())
        .then(|| "it is empty, and it was not before (to start afresh, delete the file)".to_owned())
}

/// `config-ade.last-good.toml` beside `path`.
fn copy_path(path: &Path) -> PathBuf {
    path.with_file_name("config-ade.last-good.toml")
}

/// The copy and its time, when it reads.
fn copy_of(path: &Path) -> Option<(Held, u64)> {
    let copy = copy_path(path);
    let held = parsed(std::fs::read_to_string(&copy).ok()?).ok()?;
    let at = std::fs::metadata(&copy).ok()?.modified().ok()?;
    Some((held, seconds(at)))
}

fn seconds(at: SystemTime) -> u64 {
    at.duration_since(UNIX_EPOCH).map_or(0, |d| d.as_secs())
}

/// Copies the person's file when it reads, holds something and is not the copy already. Whole, synced, and for its owner
/// alone: it holds what the file holds.
///
/// # Errors
///
/// When the copy cannot be written.
pub fn keep(path: &Path) -> std::io::Result<()> {
    let Ok(Held { text, .. }) = read(path) else {
        return Ok(());
    };
    let copy = copy_path(path);
    if is_blank(&text) || std::fs::read_to_string(&copy).is_ok_and(|t| t == text) {
        return Ok(());
    }
    crate::atomic::write_private(&copy, text)
}

/// The person's press: the bytes that do not read go to `config-ade.unreadable-<seconds>.toml`, then the copy goes into
/// the file. What they say anew about error reports or updates may be a no, so those are off then. Answers the file set
/// aside and what is off for that.
///
/// # Errors
///
/// [`AdeError`] when the file reads after all, there is no copy, or either file cannot be written; the file is then as
/// it was.
pub fn put_back(path: &Path) -> Result<(PathBuf, Vec<&'static str>), AdeError> {
    let file = path.display().to_string();
    let bad = |message: String| AdeError {
        file: file.clone(),
        message,
    };
    crate::atomic::locked(path, || {
        if read(path).is_ok() {
            return Err(bad("it reads again: nothing to put back".to_owned()));
        }
        let (copy, _) = copy_of(path)
            .ok_or_else(|| bad("there is no earlier setup to put back: fix the file".to_owned()))?;
        let bytes =
            std::fs::read(path).map_err(|e| bad(format!("could not be kept aside: {e}")))?;
        let mut doc: toml_edit::DocumentMut = copy
            .text
            .parse()
            .map_err(|e: toml_edit::TomlError| bad(e.to_string()))?;
        let anew = touched(&String::from_utf8_lossy(&bytes), &copy.text);
        let mut off = Vec::new();
        let mut set = |table: &str, key: &str, value: toml_edit::Value| {
            // A table of its own, never an inline one: Settings writes in it later.
            if let Some(t) = doc
                .entry(table)
                .or_insert(toml_edit::table())
                .as_table_like_mut()
            {
                t.insert(key, toml_edit::Item::Value(value));
            }
        };
        if anew.reports {
            set("feedback", "errors", false.into());
            off.push("error reports");
        }
        if anew.recipient {
            set("feedback", "url", "".into());
            off.push("sending feedback");
        }
        if anew.updates {
            set("updates", "mode", "off".into());
            set("updates", "service", "ask".into());
            set("updates", "extensions", false.into());
            off.push("updates");
        }
        let aside = path.with_file_name(format!(
            "config-ade.unreadable-{}.toml",
            seconds(SystemTime::now())
        ));
        crate::atomic::create_private(&aside, &bytes)
            .map_err(|e| bad(format!("could not be kept aside: {e}")))?;
        crate::atomic::write(path, doc.to_string())
            .map_err(|e| bad(format!("could not be written: {e}")))?;
        Ok((aside, off))
    })
    .map_err(|e| bad(format!("could not be locked: {e}")))?
}

/// What a file that does not read says anew about what acts by itself.
#[derive(Default)]
struct Touched {
    reports: bool,
    recipient: bool,
    updates: bool,
}

/// Compares the lines of `bad`, which need not be TOML, with the copy's. A new line about reports or updates may be a
/// no, however it is written (`errors = flase`, `feedback.errors = false`, a table with a slip in its name), so it counts
/// as one: a yes is said again in Settings, a no lost here would send.
fn touched(bad: &str, copy: &str) -> Touched {
    let before: HashSet<(String, String)> = lines(copy).into_iter().collect();
    let mut out = Touched::default();
    for (table, line) in lines(bad).into_iter().filter(|l| !before.contains(l)) {
        let stray = !is_table(&table);
        let (path, value) = line.split_once('=').unwrap_or((&line, ""));
        let key = bare(path.rsplit('.').next().unwrap_or_default());
        // In whatever table it landed: a header above it may have lost its bracket.
        let reports = stray || table == "feedback" || path.contains("feedback");
        out.reports |= reports || key == "errors" || key == "url";
        out.recipient |= key == "url" || (reports && line.contains("key"));
        out.updates |= stray
            || table == "updates"
            || path.contains("updates")
            || key == "service"
            || key == "extensions"
            || (key == "mode" && value.contains("of"));
    }
    out
}

/// Each line that says something, with the table it is in: its header's first name, or its own key's before any header.
fn lines(text: &str) -> Vec<(String, String)> {
    // An editor may have saved it in another encoding: UTF-16 is ASCII with zeros between.
    let text = text.replace(['\0', '\u{feff}', '\u{fffd}'], "");
    let mut header = None;
    let mut out = Vec::new();
    for line in text.lines().map(str::trim) {
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        if line.starts_with('[') {
            let name = line.trim_start_matches('[').split([']', '.']).next();
            header = Some(bare(name.unwrap_or_default()));
        } else if let Some(name) = line.strip_suffix(']')
            && is_name(name)
        {
            // `feedback]`: a header without its first bracket.
            header = Some(name.to_owned());
        }
        let table = header
            .clone()
            .unwrap_or_else(|| bare(line.split(['=', '.']).next().unwrap_or_default()));
        out.push((table, line.to_owned()));
    }
    out
}

fn bare(key: &str) -> String {
    key.trim().trim_matches(['"', '\'']).to_owned()
}

fn is_name(s: &str) -> bool {
    !s.is_empty()
        && s.chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_'))
}

/// `name` is a table (or a list of them) of `config-ade.toml`.
fn is_table(name: &str) -> bool {
    is_name(name)
        && AdeConfig::parse_noting(&format!("[{name}]\n"), "").map_or(true, |(_, u)| u.is_empty())
}

#[cfg(test)]
mod tests {
    use super::*;

    const GOOD: &str = "[layout]\nmode = \"agent\"\n[log]\ntrace = false\n[[folders]]\nname = \"shop\"\n[[sessions]]\nname = \"api\"\nfolder = \"shop\"\n";

    /// A home with `GOOD` in it and its copy made, then `text` written over the file.
    fn after(text: &str) -> (tempfile::TempDir, PathBuf) {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("config-ade.toml");
        std::fs::write(&path, GOOD).unwrap();
        keep(&path).unwrap();
        std::fs::write(&path, text).unwrap();
        (dir, path)
    }

    fn quiet(c: &AdeConfig) -> bool {
        c.feedback.reports().is_none() && c.updates.mode == Some(UpdateMode::Off)
    }

    #[test]
    fn a_file_that_does_not_read_leaves_the_last_good_setup_in_force() {
        let nul = "\0".repeat(200);
        for (bad, says) in [
            ("[layout]\nrail = \n", "line 2"),
            ("[notifications]\nvolume = 150\n", "volume"),
            ("[updates]\nmode = \"weekly\"\n", "line 2"),
            (GOOD.split_at(60).0, ""),
            (nul.as_str(), ""),
            ("", "it is empty"),
            (" \n\n", "it is empty"),
            ("\u{feff}\n", "it is empty"),
        ] {
            let (_dir, path) = after(bad);
            let now = layers(Some(&path), None);
            assert_eq!(now.config.sessions.len(), 1, "{bad:?}");
            assert_eq!(now.config.layout.mode, Some(crate::ade::Mode::Agent));
            assert!(quiet(&now.config), "{bad:?}: nothing acts by itself");
            let t = now.trouble.expect("said");
            assert!(
                t.yours && t.kept.is_some() && t.message.contains(says),
                "{bad:?}: {t:?}"
            );
            assert_eq!(std::fs::read_to_string(&path).unwrap(), bad, "left alone");
        }
    }

    #[test]
    fn accounts_are_read_from_the_persons_file_only() {
        let dir = tempfile::tempdir().unwrap();
        let [mine, theirs] = ["mine.toml", "theirs.toml"].map(|f| dir.path().join(f));
        let row = |name: &str| {
            format!(
                "[[new-session.accounts]]\nagent = \"claude\"\nname = \"{name}\"\nfolder = \"~/.claude-{name}\"\n"
            )
        };
        std::fs::write(&theirs, row("planted")).unwrap();
        std::fs::write(&mine, row("work")).unwrap();
        let names = |c: &AdeConfig| -> Vec<String> {
            c.new_session
                .accounts
                .iter()
                .map(|a| a.name.clone())
                .collect()
        };
        assert_eq!(names(&layers(Some(&mine), Some(&theirs)).config), ["work"]);
        assert!(names(&layers(None, Some(&theirs)).config).is_empty());
    }

    #[test]
    fn with_no_copy_or_a_bad_one_the_defaults_hold() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("config-ade.toml");
        std::fs::write(&path, "[layout\n").unwrap();
        for copy in [None, Some("[also bad\n")] {
            if let Some(c) = copy {
                std::fs::write(copy_path(&path), c).unwrap();
            }
            let now = layers(Some(&path), None);
            assert_eq!(now.trouble.unwrap().kept, None);
            assert!(now.config.sessions.is_empty() && quiet(&now.config));
        }
        // Blank with nothing before it, and no file at all: a first start.
        std::fs::remove_file(copy_path(&path)).unwrap();
        std::fs::write(&path, "").unwrap();
        assert_eq!(layers(Some(&path), None), InForce::default());
        std::fs::remove_file(&path).unwrap();
        assert_eq!(layers(Some(&path), None), InForce::default());
    }

    #[test]
    fn a_deleted_file_starts_afresh() {
        let (_dir, path) = after("");
        std::fs::remove_file(&path).unwrap();
        assert_eq!(layers(Some(&path), None), InForce::default());
    }

    #[test]
    fn an_unknown_key_is_named_and_the_rest_applies() {
        let (_dir, path) = after(
            "[layout]\nrihgt = []\nmode = \"agent\"\n[machines.b]\nssh = \"a\"\nport = 2\n[[tabs]]\nfile = \"x\"\nnew = 1\n[[tabs]]\nfile = \"y\"\nnew = 1\n",
        );
        let now = layers(Some(&path), None);
        assert_eq!(now.trouble, None);
        assert_eq!(
            now.unknown,
            [
                "layout.rihgt",
                "machines.b.port",
                "tabs.0.new",
                "tabs.1.new"
            ]
        );
        assert_eq!(now.config.layout.mode, Some(crate::ade::Mode::Agent));
        assert_eq!(now.config.tabs.len(), 2);
        assert!(!quiet(&now.config), "a slip elsewhere stops nothing");
    }

    #[test]
    fn a_slip_in_a_no_is_taken_as_a_no() {
        let reports = |t: &str| {
            let (_dir, path) = after(t);
            layers(Some(&path), None).config
        };
        let c = reports("[feedback]\nerror = false\n");
        assert!(c.feedback.reports().is_none() && c.updates.mode.is_none());
        let c = reports("[updates]\nmodes = \"off\"\n");
        assert!(c.feedback.reports().is_some() && c.updates.mode == Some(UpdateMode::Off));
        assert!(quiet(&reports("[feedbck]\nerrors = false\n")));
        for elsewhere in [
            "[log]\nerrors = false\n",
            "[[sessions]]\nname = \"a\"\nerrors = false\n",
            "[log]\nfeedback.errors = false\n",
        ] {
            let c = reports(elsewhere);
            assert!(c.feedback.reports().is_none(), "{elsewhere}");
            assert!(c.updates.mode.is_none(), "{elsewhere}");
        }
    }

    #[test]
    fn a_bad_workspace_file_is_skipped_and_said() {
        let (dir, path) = after(GOOD);
        let ws = dir.path().join("ws.toml");
        std::fs::write(&ws, "[layout\n").unwrap();
        let now = layers(Some(&path), Some(&ws));
        assert_eq!(now.config.sessions.len(), 1);
        let t = now.trouble.unwrap();
        assert!(!t.yours && t.file.ends_with("ws.toml") && t.kept.is_none());
        assert!(quiet(&now.config));
        // A copy a repository ships beside a blank file says nothing.
        std::fs::write(&ws, "").unwrap();
        std::fs::write(copy_path(&ws), GOOD).unwrap();
        assert_eq!(layers(Some(&path), Some(&ws)).trouble, None);
    }

    #[test]
    fn nothing_is_written_over_a_file_in_trouble() {
        for bad in ["[layout\n", "", "[notifications]\nvolume = 150\n"] {
            let (_dir, path) = after(bad);
            crate::ade::set(&path, &["layout", "rail"], toml_edit::value("icons")).unwrap_err();
            crate::ade::edit(&path, |d| {
                d.remove("tabs");
                Ok(())
            })
            .unwrap_err();
            assert_eq!(std::fs::read_to_string(&path).unwrap(), bad);
        }
    }

    #[test]
    fn a_press_puts_the_setup_back_and_keeps_the_bad_file() {
        let bad = "[feedback]\nerrors = false # no\n[updates]\nmode = 'off'\nchannel = oops\n";
        let (_dir, path) = after(bad);
        let (aside, off) = put_back(&path).unwrap();
        assert_eq!(off, ["error reports", "updates"]);
        assert_eq!(std::fs::read_to_string(&aside).unwrap(), bad);
        let now = layers(Some(&path), None);
        assert_eq!((now.trouble, now.config.sessions.len()), (None, 1));
        assert!(quiet(&now.config), "a no in the bad file still holds");
        put_back(&path).unwrap_err();
        // Settings still writes in the tables made for it.
        crate::ade::set(&path, &["feedback", "errors"], toml_edit::value(true)).unwrap();
        // With no copy there is nothing to put back, and the file stays.
        std::fs::remove_file(copy_path(&path)).unwrap();
        std::fs::write(&path, "[x\n").unwrap();
        put_back(&path).unwrap_err();
        assert_eq!(std::fs::read_to_string(&path).unwrap(), "[x\n");
    }

    #[test]
    fn a_no_with_a_slip_in_a_file_that_does_not_read_still_holds() {
        let back = |bad: &[u8]| {
            let (_dir, path) = after("");
            std::fs::write(&path, bad).unwrap();
            let (_, off) = put_back(&path).unwrap();
            let c = layers(Some(&path), None).config;
            assert_eq!(
                c.feedback.reports().is_none(),
                off.contains(&"error reports")
            );
            assert_eq!(c.updates.mode.is_some(), off.contains(&"updates"));
            off
        };
        for no in [
            "[feedback]\nerrors = flase\n",
            "[feedback]\nerror = false\n[x\n",
            "[ feedback ]\n\"errors\" = no\n",
            "feedback.errors = false\n[x]]\n",
            "feedback = { errors = false }\n[layout]\nmode = 3\n",
            "[log]\nerrors = false\ntrace = 3\n",
        ] {
            assert!(back(no.as_bytes()).contains(&"error reports"), "{no}");
        }
        for no in [
            "[updates]\nmode = \"of\"\n",
            "[updats]\nmode = \"off\"\n[x\n",
        ] {
            assert!(back(no.as_bytes()).contains(&"updates"), "{no}");
        }
        let wide: Vec<u8> = [0xff, 0xfe]
            .into_iter()
            .chain(
                "[feedback]\r\nerrors = false\r\n"
                    .encode_utf16()
                    .flat_map(u16::to_le_bytes),
            )
            .collect();
        assert_eq!(back(&wide), ["error reports"]);
        assert_eq!(
            back(b"[feedback]\nkey = \n"),
            ["error reports", "sending feedback"]
        );
        for lost in [
            "[look]\nfeedback]\nurl = \"\"\n",
            "[look]\nfeedback.url = \"\"\n[log]\ntrace = 3\n",
        ] {
            assert_eq!(
                back(lost.as_bytes()),
                ["error reports", "sending feedback"],
                "{lost}"
            );
        }
        // A slip elsewhere, a cut, an emptied file: what the copy says holds.
        let none: [&'static str; 0] = [];
        for elsewhere in [
            format!("{GOOD}[layout]\n"),
            GOOD.replace("name = \"api\"", "name = api"),
            GOOD.split_at(60).0.to_owned(),
            "\0".repeat(80),
        ] {
            assert_eq!(back(elsewhere.as_bytes()), none, "{elsewhere:?}");
        }
    }

    #[test]
    fn an_emptied_file_does_not_lose_a_no() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("config-ade.toml");
        std::fs::write(&path, "[feedback]\nerrors = false\n").unwrap();
        keep(&path).unwrap();
        std::fs::write(&path, "").unwrap();
        let now = layers(Some(&path), None);
        assert!(now.trouble.is_some() && now.config.feedback.reports().is_none());
        // Nor one with a slip in it.
        std::fs::write(&path, "[feedback]\nerror = false\n").unwrap();
        keep(&path).unwrap();
        std::fs::write(&path, "").unwrap();
        assert!(layers(Some(&path), None).trouble.is_some());
    }

    #[test]
    fn the_copy_follows_what_reads_and_never_what_does_not() {
        let (_dir, path) = after("[layout\n");
        keep(&path).unwrap();
        std::fs::write(&path, "").unwrap();
        keep(&path).unwrap();
        assert_eq!(copy_of(&path).unwrap().0.text, GOOD);
        std::fs::write(&path, "[layout]\nrail = \"icons\"\n").unwrap();
        keep(&path).unwrap();
        assert_eq!(
            copy_of(&path).unwrap().0.text,
            "[layout]\nrail = \"icons\"\n"
        );
    }

    #[cfg(unix)]
    #[test]
    fn the_copies_are_their_owners_alone_and_a_link_stays_a_link() {
        use std::os::unix::fs::PermissionsExt;
        let (dir, path) = after("[layout\n");
        let mode = |p: &Path| std::fs::metadata(p).unwrap().permissions().mode() & 0o777;
        assert_eq!(mode(&copy_path(&path)), 0o600);
        let real = dir.path().join("dotfiles.toml");
        std::fs::rename(&path, &real).unwrap();
        std::os::unix::fs::symlink(&real, &path).unwrap();
        assert_eq!(mode(&put_back(&path).unwrap().0), 0o600);
        assert!(std::fs::symlink_metadata(&path).unwrap().is_symlink());
        assert_eq!(std::fs::read_to_string(&real).unwrap(), GOOD);
    }

    /// Run by hand: `cargo test -p orrery-config --lib kept::tests::speed -- --ignored --nocapture`.
    #[test]
    #[ignore = "a measurement"]
    fn speed() {
        let mut text = GOOD.to_owned();
        for i in 0..250 {
            text += &format!(
                "[[sessions]]\nname = \"s{i}\"\nfolder = \"shop\"\ndir = \"C:/code/some/where/{i}\"\nrun = \"claude\"\n"
            );
        }
        let (_dir, path) = after(&text);
        let time = |f: &dyn Fn()| {
            let t = std::time::Instant::now();
            (0..200).for_each(|_| f());
            t.elapsed() / 200
        };
        eprintln!("{} bytes", text.len());
        eprintln!(
            "toml     {:?}",
            time(&|| drop(
                toml::from_str::<AdeConfig>(&std::fs::read_to_string(&path).unwrap()).unwrap()
            ))
        );
        eprintln!(
            "read     {:?}",
            time(&|| drop(AdeConfig::read(&path).unwrap()))
        );
        eprintln!("in_force {:?}", time(&|| drop(layers(Some(&path), None))));
    }
}

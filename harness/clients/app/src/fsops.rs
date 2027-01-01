//! A view's `run("fs.mkdir" | "fs.rename" | "fs.remove" | "fs.trash" | "reveal", args)`, from the shell as
//! `orrery.fs { ext, name, args }` (a pane's header action), or from the view itself, whose `key` says its session
//! ([`crate::host::session_for`]). The first four go to the node of the machine that session
//! runs on (`fs.trash` this computer's only), as `view.mkdir` / `view.rename` / `view.remove` / `view.trash`, which checks the extension's
//! `[requires] write` and keeps the paths inside the session's folder. `reveal` opens this computer's
//! file manager at a path inside the agent's folder, and is refused for an agent on another machine; `open` is
//! the same with the app this computer gives the file's kind.
//! `orrery.files` lists a folder for the shell's Go to, on the machine the agent is on.

use std::path::{Path, PathBuf};

use serde_json::{Value, json};

use crate::host::{Core, Reply};

/// Serves `orrery.fs`.
pub fn serve(core: &Core) {
    let c = core.clone();
    core.shell.handle("orrery.fs", move |call| {
        let d = call.data().clone();
        let ext = d["ext"].as_str().unwrap_or_default().to_owned();
        asked(&c, "", &ext, &d, Box::new(move |r| call.reply(r)));
    });
    // New agent's branches and new worktree (`orrery.git { folder, machine, args }` -> `{ code, out, err }`): the
    // dialog is the person's own act; the commands are the `git_allowed` shapes (the rail's changed lines too).
    // This computer only.
    core.shell.handle("orrery.git", move |call| {
        let d = call.data();
        let folder = d["folder"].as_str().unwrap_or_default().to_owned();
        let machine = d["machine"]
            .as_str()
            .unwrap_or(crate::machines::LOCAL)
            .to_owned();
        let args: Vec<String> = d["args"]
            .as_array()
            .map(|a| {
                a.iter()
                    .map(|v| v.as_str().unwrap_or_default().to_owned())
                    .collect()
            })
            .unwrap_or_default();
        if machine != crate::machines::LOCAL {
            return call.reply(Err(refused(
                format!("branches and worktrees are read on this computer only, not on {machine}"),
                "start the agent in the folder as it is, and switch branch in its terminal",
            )));
        }
        // git may take seconds on a large repository: not on the UI thread.
        std::thread::spawn(move || call.reply(git(&folder, &args)));
    });
    // What else is in a worktree Delete may remove (`orrery.worktree { folder }`, [`worktree_holds`], and `keys`: those
    // of the person's file for which nothing is removed). This computer only: the shell asks for no other.
    core.shell.handle("orrery.worktree", move |call| {
        let folder = call.data()["folder"]
            .as_str()
            .unwrap_or_default()
            .to_owned();
        std::thread::spawn(move || {
            let (made, strange) = made_and_strange(orrery_config::ade::user_path());
            call.reply(worktree_holds(&folder, &made).map(|mut v| {
                v["keys"] = json!(strange);
                v
            }));
        });
    });
    // Go to's files (`orrery.files { folder, machine }` -> `{ paths, capped }`): the shell's own call, so no
    // consent, but only the workspace or an open agent's folder, listed on the machine it is on.
    let c = core.clone();
    core.shell.handle("orrery.files", move |call| {
        let d = call.data();
        let folder = d["folder"].as_str().unwrap_or_default().to_owned();
        let machine = d["machine"].as_str().unwrap_or(crate::machines::LOCAL).to_owned();
        let tabs = c.shared.lock().tabs.clone();
        let (core, reply): (Core, Reply) = (c.clone(), Box::new(move |r| call.reply(r)));
        if let Err(why) = files_allowed(&folder, &machine, &core.workspace, &tabs) {
            return reply(Err(why));
        }
        if machine == crate::machines::LOCAL {
            core.rt.spawn(async move {
                reply(orrery_transport::view::files(Path::new(&folder)).await.map_err(error));
            });
            return;
        }
        let Some(node) = crate::machines::node(&machine) else {
            return reply(Err(error(format!(
                "not connected to {machine}: reconnect it in Machines (ctrl+space m), then try again"
            ))));
        };
        core.rt.spawn(async move {
            let request = json!({ "t": orrery_transport::view::VIEW_FILES, "folder": folder });
            reply(node.request(request).await.map_err(|r| r.to_string()));
        });
    });
}

/// What the shell may ask git for (`orrery.git`): New agent's branches, the repository's top and branch, and a
/// new worktree; the rail's changed lines of an agent's folder (`diff --shortstat HEAD`). Anything else is
/// refused: the shell never runs a git command this list does not name.
///
/// # Errors
///
/// The arguments are not one of these shapes, each named in the message.
///
/// Deleting a session (audit A18) adds two, for a worktree Orrery made only (`made`, [`made_worktrees`]):
/// `worktree remove <dir>` and `branch -d <branch>`. Never `--force` or `-D`: git keeps a worktree with changes and a
/// branch not merged, and says so in `err`. Before them it looks at what would go (`ui/spawn.ts`): what is not
/// committed or ignored, commits not merged or on no branch, a submodule, and the main repository's folder.
pub fn git_allowed(args: &[String], made: &[(String, String)]) -> Result<bool, String> {
    let a: Vec<&str> = args.iter().map(String::as_str).collect();
    let plain = |s: &str| !s.is_empty() && !s.starts_with('-');
    match a.as_slice() {
        ["branch", "--list", "--format=%(refname:short)"]
        | ["branch", "--list", "--remotes", "--format=%(refname:short)"]
        | ["rev-parse", "--show-toplevel", "--abbrev-ref", "HEAD"]
        | ["diff", "--shortstat", "HEAD"]
        | ["rev-parse", "--path-format=absolute", "--git-common-dir"]
        | [
            "status",
            "--porcelain=v1",
            "-z",
            "--branch",
            "--untracked-files=all",
            "--ignored=matching",
            "--ignore-submodules=none",
        ]
        | ["ls-files", "--", ".gitmodules"]
        | [
            "rev-list",
            "--count",
            "HEAD",
            "--not",
            "--branches",
            "--remotes",
            "--tags",
        ] => Ok(true),
        ["rev-list", "--count", tip, "--not", "HEAD"]
            if tip.strip_prefix("refs/heads/").is_some_and(plain) =>
        {
            Ok(true)
        }
        ["worktree", "add", dir, branch] if plain(dir) && plain(branch) => Ok(false),
        ["worktree", "add", "-b", branch, dir] if plain(dir) && plain(branch) => Ok(false),
        ["worktree", "remove", dir] if plain(dir) => {
            if made
                .iter()
                .any(|(d, _)| orrery_transport::view::same_folder(Path::new(d), Path::new(dir)))
            {
                Ok(false)
            } else {
                Err(refused(
                    format!("`{dir}` is no worktree Orrery made for a saved session"),
                    "remove it in a terminal with git worktree remove, if you mean to",
                ))
            }
        }
        ["branch", "-d", branch] if plain(branch) => {
            if made.iter().any(|(_, b)| b == branch) {
                Ok(false)
            } else {
                Err(refused(
                    format!(
                        "`{branch}` is no branch of a worktree Orrery made for a saved session"
                    ),
                    "delete it in a terminal with git branch -d, if you mean to",
                ))
            }
        }
        _ => Err(error(
            "the shell asks git only for `branch --list` (with `--remotes` or not), `rev-parse`, `diff --shortstat HEAD`, `worktree add <folder> <branch>`, what a worktree holds (`status`, `ls-files -- .gitmodules`, `rev-list --count`), and for a worktree Orrery made `worktree remove <folder>` and `branch -d <branch>`: anything else is run in a terminal",
        )),
    }
}

/// The `(dir, branch)` of every `[[sessions]]` the person's own file marks `worktree = true` (never a repository's
/// layer: a repository cannot ask for its folders to be removed), leaving out a folder another session also uses. The
/// file itself, never its copy: what git may remove is not read from a setup of before.
fn made_worktrees(file: Option<PathBuf>) -> Vec<(String, String)> {
    let (made, strange) = made_and_strange(file);
    if strange.is_empty() { made } else { Vec::new() }
}

/// [`made_worktrees`], and the keys no one knows for which it answers none: `dri = ` in another row, or
/// `[[sesions]]`, may name the same folder.
fn made_and_strange(file: Option<PathBuf>) -> (Vec<(String, String)>, Vec<String>) {
    file.and_then(|f| std::fs::read_to_string(f).ok())
        .and_then(|t| orrery_config::ade::AdeConfig::parse_noting(&t, "").ok())
        .map(|(c, mut unknown)| {
            unknown.retain(|k| !k.contains('.') || k.starts_with("sessions."));
            (made_of(&c.sessions), unknown)
        })
        .unwrap_or_default()
}

fn made_of(sessions: &[orrery_config::ade::Session]) -> Vec<(String, String)> {
    let same = |a: &str, b: &str| orrery_transport::view::same_folder(Path::new(a), Path::new(b));
    sessions
        .iter()
        .filter(|s| s.worktree)
        .filter_map(|s| Some((s.dir.clone()?, s.branch.clone()?)))
        .filter(|(d, _)| {
            sessions
                .iter()
                .filter(|o| o.dir.as_deref().is_some_and(|x| same(x, d)))
                .count()
                == 1
        })
        .collect()
}

/// Runs one allowed git command in `folder` on this computer: `{ code, out, err }`, whatever git's exit code.
fn git(folder: &str, args: &[String]) -> Result<Value, String> {
    // The file is read only for the two commands that need it.
    let made = if matches!(
        args.first().map(String::as_str),
        Some("worktree" | "branch")
    ) {
        made_worktrees(orrery_config::ade::user_path())
    } else {
        Vec::new()
    };
    git_in(folder, args, &made)
}

/// `orrery.git` with the worktrees git may remove given (`made`, as [`git_allowed`] takes them).
///
/// # Errors
///
/// A command [`git_allowed`] refuses, a folder that is not there (`"code": "missing"`), a worktree to remove that a
/// program still uses or that holds what git must not reach ([`inside`]), or git that could not run. A refusal of
/// git's own is no error: it is in the answer.
///
/// `status` answers two fields more: `sum`, which changes with any line of it, and `more`, true when `out` is cut.
pub fn git_in(folder: &str, args: &[String], made: &[(String, String)]) -> Result<Value, String> {
    let read_only = git_allowed(args, made)?;
    is_here(folder)?;
    let mut before: &[&str] = if read_only {
        // A read takes no lock: an agent's own git in that folder is never made to wait.
        &["--no-optional-locks"]
    } else {
        &[]
    };
    if let [cmd, what, dir] = args
        && cmd == "worktree"
        && what == "remove"
    {
        // Read again here: the shell looked a moment ago.
        if let Some(held) = inside(Path::new(dir))?.0 {
            return Err(refused(
                held.why(),
                "Move it away, then delete the session again",
            ));
        }
        #[cfg(windows)]
        free(Path::new(dir))?;
        // Git looks for new files as the person's setting says, and one that hides them would lose them.
        before = &["-c", "status.showUntrackedFiles=all"];
    }
    let out = run_git(folder, before, args)?;
    let mut answer = json!({
        "code": out.status.code().unwrap_or(-1),
        "err": String::from_utf8_lossy(&out.stderr),
    });
    let mut shown = out.stdout.as_slice();
    if args.first().is_some_and(|a| a == "status") {
        use std::hash::{DefaultHasher, Hash as _, Hasher as _};
        let mut sum = DefaultHasher::new();
        shown.hash(&mut sum);
        answer["sum"] = json!(format!("{:x}", sum.finish()));
        answer["more"] = json!(shown.len() > STATUS_CAP);
        shown = whole_fields(shown, STATUS_CAP);
    }
    answer["out"] = json!(String::from_utf8_lossy(shown));
    Ok(answer)
}

/// As much of `status` as the shell is given: some 10 000 files.
const STATUS_CAP: usize = 1024 * 1024;

/// `out`, or its fields that end within `cap`.
fn whole_fields(out: &[u8], cap: usize) -> &[u8] {
    if out.len() <= cap {
        return out;
    }
    let end = out[..cap].iter().rposition(|b| *b == 0);
    &out[..end.map_or(0, |at| at + 1)]
}

fn is_here(folder: &str) -> Result<(), String> {
    if Path::new(folder).is_dir() {
        return Ok(());
    }
    Err(json!({
        "refused": {
            "why": format!("`{folder}` is not a folder on this computer"),
            "fix": "type the full path of the folder the agent starts in",
        },
        "code": "missing",
    })
    .to_string())
}

/// `git <before> -C <folder> <args>`, in English whatever the person's language: the shell reads some of its words.
fn run_git<S: AsRef<std::ffi::OsStr>>(
    folder: &str,
    before: &[&str],
    args: &[S],
) -> Result<std::process::Output, String> {
    let mut command = std::process::Command::new("git");
    command
        .args(before)
        .arg("-C")
        .arg(folder)
        .args(args)
        .env("LC_ALL", "C")
        .stdin(std::process::Stdio::null());
    #[cfg(windows)]
    std::os::windows::process::CommandExt::creation_flags(&mut command, 0x0800_0000);
    command.output().map_err(|e| {
        refused(
            format!("git could not run ({e})"),
            "install git and put it on PATH, then open New agent again",
        )
    })
}

/// What `status` does not say of a worktree Delete may remove (`orrery.worktree { folder }`), each of which git would
/// lose without a word: `{ made, unseen, holds, whole }`.
/// - `made`: it is one of `made`, so `worktree remove` is allowed.
/// - `unseen`: its files marked so that git does not look at them (`skip-worktree`, `assume-unchanged`) that are on
///   disk. Whether they were edited is not known: only a sparse checkout's, which are not there, are left out.
/// - `holds`: what it holds that must not go, in words ([`inside`]); null when nothing was found.
/// - `whole`: false when there was too much to look through.
///
/// # Errors
///
/// A folder that is not there (`"code": "missing"`) or cannot be read, or git that could not list its files.
pub fn worktree_holds(folder: &str, made: &[(String, String)]) -> Result<Value, String> {
    use orrery_transport::view::same_folder;
    is_here(folder)?;
    let dir = Path::new(folder);
    let out = run_git(folder, &["--no-optional-locks"], &["ls-files", "-v", "-z"])?;
    if !out.status.success() {
        return Err(error(String::from_utf8_lossy(&out.stderr).trim()));
    }
    let unseen = String::from_utf8_lossy(&out.stdout)
        .split('\0')
        .filter_map(|l| l.split_once(' '))
        .filter(|(mark, file)| {
            mark.starts_with(|c: char| c == 'S' || c.is_ascii_lowercase())
                && dir.join(file).symlink_metadata().is_ok()
        })
        .count();
    let (held, whole) = inside(dir)?;
    Ok(json!({
        "made": made.iter().any(|(d, _)| same_folder(Path::new(d), dir)),
        "unseen": unseen,
        "holds": held.map(|h| h.why()),
        "whole": whole,
    }))
}

/// What a worktree must not be removed with, its path from the worktree's top.
#[derive(Debug, PartialEq)]
enum Held {
    /// Another repository or a worktree of one: git calls it an ignored folder, and says nothing of what it holds.
    Repository(String),
    /// A junction to a folder outside.
    #[cfg_attr(not(windows), allow(dead_code))]
    Link(String),
}

impl Held {
    fn why(&self) -> String {
        match self {
            Self::Repository(at) => format!("{at} in it is a repository of its own"),
            Self::Link(at) => {
                format!("{at} in it leads to a folder outside, which git would empty")
            }
        }
    }
}

/// The most entries [`inside`] reads.
const INSIDE_CAP: usize = 500_000;

/// The first thing in the worktree `dir` it must not be removed with, and whether all of it was looked at. Git 2.45
/// for Windows deletes what is behind a junction (`mklink /J`, proved by hand), so one that leads outside keeps the
/// worktree; elsewhere a link is only unlinked.
///
/// Limits: a bare repository has no `.git` and is not seen; a link to a folder is one whatever its kind.
fn inside(dir: &Path) -> Result<(Option<Held>, bool), String> {
    let unread =
        |at: &Path, e: std::io::Error| error(format!("{} cannot be read ({e})", at.display()));
    #[cfg(windows)]
    let root = std::fs::canonicalize(dir).map_err(|e| unread(dir, e))?;
    let named = |p: &Path| {
        let p = p.strip_prefix(dir).unwrap_or(p);
        p.to_string_lossy().replace('\\', "/")
    };
    let (mut folders, mut seen) = (vec![dir.to_owned()], 0);
    while let Some(at) = folders.pop() {
        let entries = match std::fs::read_dir(&at) {
            Ok(l) => l,
            // Gone since it was listed: a build or a test cleaning up.
            Err(e) if e.kind() == std::io::ErrorKind::NotFound && at != dir => continue,
            Err(e) => return Err(unread(&at, e)),
        };
        for entry in entries {
            seen += 1;
            if seen > INSIDE_CAP {
                return Ok((None, false));
            }
            let entry = entry.map_err(|e| unread(&at, e))?;
            if entry.file_name() == ".git" && at != dir {
                return Ok((Some(Held::Repository(named(&at))), true));
            }
            let kind = entry.file_type().map_err(|e| unread(&entry.path(), e))?;
            if kind.is_dir() {
                folders.push(entry.path());
            }
            #[cfg(windows)]
            if kind.is_symlink()
                && let Ok(to) = std::fs::canonicalize(entry.path())
                && to.is_dir()
                && !to.starts_with(&root)
            {
                return Ok((Some(Held::Link(named(&entry.path()))), true));
            }
        }
    }
    Ok((None, true))
}

/// Whether git can remove all of `dir`, asked before it starts: Windows keeps a folder a program runs in and a file it
/// has open, git finds out halfway, and what it deleted by then is gone. So everything in it is opened as a delete
/// opens it, and nothing is changed. A program that just ended may hold one a moment longer: 2 s of waits in all.
///
/// A rename there and back would be quicker and is wrong both ways (proved in the tests): it is refused for the node's
/// own watch on a file in it, which git's delete does not mind, and passes while a program of its own runs.
///
/// Limits: a file opened between this and git's delete is not seen; 45 000 files take about 4 s.
#[cfg(windows)]
fn free(dir: &Path) -> Result<(), String> {
    let mut held = deletable(dir, true);
    // The one that was held alone is tried again, then all of it: a big worktree takes longer to read than the 2 s.
    for _ in 0..20 {
        let Err((path, _)) = held else { break };
        std::thread::sleep(std::time::Duration::from_millis(100));
        held = deletable(&path, path.is_dir());
        if held.is_ok() {
            held = deletable(dir, true);
        }
    }
    held.map_err(|(path, e)| {
        if e.raw_os_error() == Some(IN_USE) {
            refused(
                format!("a program still uses {}", path.display()),
                "Close it, then delete the session again",
            )
        } else {
            refused(
                format!("{} cannot be deleted ({e})", path.display()),
                "Give your user the right to delete it, then delete the session again",
            )
        }
    })
}

/// Windows' `ERROR_SHARING_VIOLATION`.
#[cfg(windows)]
const IN_USE: i32 = 32;

/// The first of `path` (a folder: `dir`) and what is in it that could not be deleted, and why. A link is looked at,
/// never what it leads to.
#[cfg(windows)]
fn deletable(path: &Path, dir: bool) -> Result<(), (PathBuf, std::io::Error)> {
    use std::os::windows::fs::OpenOptionsExt as _;
    const DELETE: u32 = 0x0001_0000;
    const WRITE: u32 = 0x2;
    // A folder opens only with the first; the second opens a link itself.
    const BACKUP_SEMANTICS_AND_REPARSE_POINT: u32 = 0x0200_0000 | 0x0020_0000;
    let open = |access: u32| {
        std::fs::OpenOptions::new()
            .access_mode(access)
            .custom_flags(BACKUP_SEMANTICS_AND_REPARSE_POINT)
            .open(path)
    };
    let failed = |e: std::io::Error| match e.kind() {
        std::io::ErrorKind::NotFound => Ok(()),
        _ => Err((path.to_owned(), e)),
    };
    if !dir {
        // A running program's file opens for a delete, which then fails: only a write is refused at the open. A
        // read-only file refuses a write too, and git deletes it.
        let Err(no) = open(DELETE | WRITE) else {
            return Ok(());
        };
        return match open(DELETE) {
            Ok(file) if no.raw_os_error() == Some(IN_USE) && links(&file) < 2 => failed(no),
            Ok(_) => Ok(()),
            Err(e) => failed(e),
        };
    }
    let entries = match open(DELETE).and_then(|_| std::fs::read_dir(path)) {
        Ok(l) => l,
        Err(e) => return failed(e),
    };
    for entry in entries {
        match entry.and_then(|x| Ok((x.path(), x.file_type()?.is_dir()))) {
            Ok((path, dir)) => deletable(&path, dir)?,
            Err(e) => return failed(e),
        }
    }
    Ok(())
}

/// How many names the file has. A running program's file with another name is deleted here all the same: pnpm links
/// every checkout's packages to one store, so another folder's dev server does not keep this one. 1 when not known.
#[cfg(windows)]
fn links(file: &std::fs::File) -> u32 {
    use std::os::windows::io::{AsRawHandle as _, RawHandle};

    #[link(name = "kernel32")]
    unsafe extern "system" {
        // `BY_HANDLE_FILE_INFORMATION`: thirteen `u32`, the eleventh `nNumberOfLinks`.
        fn GetFileInformationByHandle(file: RawHandle, info: *mut [u32; 13]) -> i32;
    }
    let mut info = [0; 13];
    // SAFETY: the handle is `file`'s, open through the call, and `info` is the size the call writes.
    match unsafe { GetFileInformationByHandle(file.as_raw_handle(), &raw mut info) } {
        0 => 1,
        _ => info[10],
    }
}

/// Go to lists the workspace (this computer's) or the folder of an agent open on `machine`; nothing else.
fn files_allowed(
    folder: &str,
    machine: &str,
    workspace: &Path,
    tabs: &Value,
) -> Result<(), String> {
    use orrery_transport::view::same_folder;
    let local = machine == crate::machines::LOCAL;
    let open = tabs.as_array().into_iter().flatten().any(|t| {
        t["kind"] != "view"
            && t["machine"].as_str().unwrap_or(crate::machines::LOCAL) == machine
            && t["cwd"]
                .as_str()
                .is_some_and(|c| same_folder(Path::new(c), Path::new(folder)))
    });
    if open || (local && same_folder(workspace, Path::new(folder))) {
        return Ok(());
    }
    Err(refused(
        format!("`{folder}` is neither the workspace nor an open agent's folder"),
        "focus an agent's tab, then open Go to again",
    ))
}

/// The folder a caller's action may name (decision 0209): `path` when it is, exactly, one of `own` (the person's
/// saved folders on this computer, [`crate::sessions::saved`]) or the folder of a terminal open in `tabs` on this
/// computer. The answer is the stored folder, never the caller's text. `None` for anything else: a folder inside one,
/// its parent, a terminal on another machine. The caller says the refusal.
///
/// Limits: the same folder as [`orrery_transport::view::same_folder`] has it (either slash, any case on Windows, a
/// trailing slash), so a link to a folder is not that folder.
#[must_use]
pub fn working_folder(path: &str, own: &[String], tabs: &Value) -> Option<String> {
    use orrery_transport::view::same_folder;
    let same = |stored: &&str| same_folder(Path::new(stored), Path::new(path));
    let open = tabs
        .as_array()
        .into_iter()
        .flatten()
        .filter(|t| {
            t["kind"] != "view"
                && t["machine"].as_str().unwrap_or(crate::machines::LOCAL) == crate::machines::LOCAL
                && t["terminal"].as_str().is_some_and(|id| !id.is_empty())
        })
        .filter_map(|t| t["cwd"].as_str());
    own.iter()
        .map(String::as_str)
        .chain(open)
        .find(same)
        .map(str::to_owned)
}

fn error(why: impl Into<String>) -> String {
    json!({ "error": why.into() }).to_string()
}

fn refused(why: impl Into<String>, fix: impl Into<String>) -> String {
    json!({ "refused": { "why": why.into(), "fix": fix.into() } }).to_string()
}

/// The commands of this module, as a view's `run` names them.
pub(crate) const COMMANDS: [&str; 6] = [
    "fs.mkdir",
    "fs.rename",
    "fs.remove",
    "fs.trash",
    "reveal",
    "open",
];

/// Runs `{ name, args }` of the view `key` (empty: no view, the session in front). The session is read now, before
/// anything else can come to the front.
pub(crate) fn asked(core: &Core, key: &str, ext: &str, d: &Value, reply: Reply) {
    let on = crate::host::session_for(&core.shared.lock(), key);
    let on = match on {
        Ok(on) => on,
        Err(why) => return reply(Err(why.to_string())),
    };
    let name = d["name"].as_str().unwrap_or_default().to_owned();
    let args: Vec<String> = d["args"]
        .as_array()
        .into_iter()
        .flatten()
        .map(|v| v.as_str().unwrap_or_default().to_owned())
        .collect();
    let (core, ext) = (core.clone(), ext.to_owned());
    // The extensions are read from disk: not on the UI thread.
    std::thread::spawn(move || run(&core, &on, &ext, &name, &args, reply));
}

/// `focus`: the session it is for, as [`crate::host::session_for`] gives it.
fn run(core: &Core, focus: &Value, ext: &str, name: &str, args: &[String], reply: Reply) {
    let cwd = focus["cwd"]
        .as_str()
        .filter(|c| !c.is_empty())
        .map(str::to_owned);
    let machine = focus["machine"]
        .as_str()
        .unwrap_or(crate::machines::LOCAL)
        .to_owned();
    let Some(cwd) = cwd else {
        return reply(Err(refused(
            "no agent is focused, so there is no folder to change",
            "open an agent's tab, then try again",
        )));
    };
    if name == "reveal" || name == "open" {
        return reply(reveal(args, &cwd, &machine, name == "reveal").map(|()| Value::Null));
    }
    let mut request = match request(name, args, &cwd) {
        Ok(r) => r,
        Err(why) => return reply(Err(error(why))),
    };
    if let Err(why) = trash_here(name, &machine) {
        return reply(Err(why));
    }
    // The node checks the call against one of the extension's views: any of them, the grant is the extension's.
    let Some(surface) = crate::extensions::with_views(&core.workspace)
        .into_iter()
        .find(|i| i.id == ext)
        .and_then(|i| i.manifest.views.keys().next().cloned())
    else {
        return reply(Err(error(format!(
            "no extension `{ext}` with a view is installed: install it, then try again"
        ))));
    };
    request["ext"] = json!(ext);
    request["surface"] = json!(surface);
    let node = if machine == crate::machines::LOCAL {
        core.node.lock().clone()
    } else {
        crate::machines::node(&machine)
    };
    let Some(node) = node else {
        return reply(Err(error(format!(
            "not connected to the node of {machine}: reconnect it in Machines (ctrl+space m), then try again"
        ))));
    };
    core.rt.spawn(async move {
        reply(node.request(request).await.map_err(|r| r.to_string()));
    });
}

/// The node's request for `fs.<op>` with `args`, the agent's folder `cwd` its `cwd`; or what is wrong with the args.
fn request(name: &str, args: &[String], cwd: &str) -> Result<Value, String> {
    let given = |n: usize| args.len() == n && args.iter().all(|a| !a.trim().is_empty());
    match name {
        "fs.mkdir" if given(1) => Ok(json!({ "t": "view.mkdir", "path": args[0], "cwd": cwd })),
        "fs.remove" if given(1) => Ok(json!({ "t": "view.remove", "path": args[0], "cwd": cwd })),
        "fs.trash" if given(1) => Ok(json!({ "t": "view.trash", "path": args[0], "cwd": cwd })),
        "fs.rename" if given(2) => {
            Ok(json!({ "t": "view.rename", "from": args[0], "to": args[1], "cwd": cwd }))
        }
        "fs.mkdir" | "fs.remove" | "fs.trash" => {
            Err(format!("{name} takes one path: run(\"{name}\", [path])"))
        }
        "fs.rename" => Err(
            "fs.rename takes the path and its new path: run(\"fs.rename\", [from, to])".to_owned(),
        ),
        other => Err(format!(
            "`{other}` is not an fs command: fs.mkdir, fs.rename, fs.remove, fs.trash or reveal"
        )),
    }
}

/// `fs.trash` on this computer only: another machine's trash is out of the person's sight, so nothing goes there.
fn trash_here(name: &str, machine: &str) -> Result<(), String> {
    if name != "fs.trash" || machine == crate::machines::LOCAL {
        return Ok(());
    }
    Err(refused(
        format!("the agent runs on {machine}, and a file there cannot go to this computer's trash"),
        "delete it permanently instead: run(\"fs.remove\", [path])",
    ))
}

/// `reveal <path>`: this computer's file manager, at `path`, inside the agent's folder `cwd`.
fn reveal(args: &[String], cwd: &str, machine: &str, select: bool) -> Result<(), String> {
    let [path] = args else {
        return Err(error(
            "reveal or open takes one path: run(\"reveal\", [path])",
        ));
    };
    if machine != crate::machines::LOCAL {
        return Err(refused(
            format!("the agent runs on {machine}, and its files are there, not on this computer"),
            "open the folder on that machine, or use the agent's terminal",
        ));
    }
    let path = reveal_target(Path::new(cwd), Path::new(path))?;
    // `open` from a view never runs a program: only a person's own click opens one (`open_with_os` direct).
    if !select && runs_when_opened(&path) {
        return Err(refused(
            format!(
                "`{}` is a program or a shortcut, and opening it would run it",
                path.display()
            ),
            "Reveal it instead: run(\"reveal\", [path]) shows it in the file manager",
        ));
    }
    open_with_os(&path, select).map_err(|e| {
        error(format!(
            "could not open it: {e}; open {} by hand",
            path.display()
        ))
    })
}

/// `path` resolved on disk, when it is the agent's folder or inside it.
fn reveal_target(cwd: &Path, path: &Path) -> Result<std::path::PathBuf, String> {
    let fix = format!("show only what is inside {}", cwd.display());
    let root = std::fs::canonicalize(cwd).map_err(|e| {
        refused(
            format!("the agent's folder cannot be read: {e}"),
            "check it still exists",
        )
    })?;
    let full = std::fs::canonicalize(cwd.join(path)).map_err(|e| {
        refused(
            format!("`{}` cannot be reached: {e}", path.display()),
            "check it still exists, then refresh",
        )
    })?;
    if !full.starts_with(&root) {
        return Err(refused(
            format!("`{}` is outside the agent's folder", path.display()),
            fix,
        ));
    }
    Ok(full)
}

/// Whether the system runs `path` when it is opened: a program, a script, an installer or a shortcut to one.
/// Windows: `PATHEXT` and the kinds Explorer runs besides; macOS: `.app`, `.command` and the like, or the
/// executable bit; elsewhere the executable bit (and `.desktop`, which `xdg-open` launches).
// shortcut: a kind by name or mode, not by content (a `.txt` an app was told to run is opened); add kinds here as found.
fn runs_when_opened(path: &Path) -> bool {
    let ext = path
        .extension()
        .map(|e| format!(".{}", e.to_string_lossy().to_ascii_lowercase()));
    #[cfg(windows)]
    {
        let pathext = std::env::var("PATHEXT")
            .unwrap_or_else(|_| ".COM;.EXE;.BAT;.CMD;.VBS;.VBE;.JS;.JSE;.WSF;.WSH;.MSC".into());
        let more = [
            ".lnk",
            ".url",
            ".hta",
            ".scr",
            ".msi",
            ".msp",
            ".ps1",
            ".pif",
            ".cpl",
            ".reg",
            ".jar",
            ".appref-ms",
        ];
        ext.is_some_and(|e| {
            more.contains(&e.as_str()) || pathext.split(';').any(|p| p.eq_ignore_ascii_case(&e))
        })
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt as _;
        let kinds: &[&str] = if cfg!(target_os = "macos") {
            &[
                ".app",
                ".command",
                ".tool",
                ".terminal",
                ".pkg",
                ".mpkg",
                ".workflow",
            ]
        } else {
            &[".desktop"]
        };
        ext.is_some_and(|e| kinds.contains(&e.as_str()))
            || std::fs::metadata(path)
                .is_ok_and(|m| m.is_file() && m.permissions().mode() & 0o111 != 0)
    }
}

/// `path` shown in the file manager (`select`), or opened with the app the system gives its kind (the log file).
pub(crate) fn open_with_os(path: &Path, select: bool) -> std::io::Result<()> {
    let mut command;
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt as _;
        // `canonicalize` gives `\\?\C:\…`, which Explorer does not take.
        let shown = path.to_string_lossy();
        let shown = shown.strip_prefix(r"\\?\").unwrap_or(&shown);
        command = std::process::Command::new("explorer");
        command.raw_arg(if select {
            format!("/select,\"{shown}\"")
        } else {
            format!("\"{shown}\"")
        });
    }
    #[cfg(target_os = "macos")]
    {
        command = std::process::Command::new("open");
        if select {
            command.arg("-R");
        }
        command.arg(path);
    }
    #[cfg(all(unix, not(target_os = "macos")))]
    {
        command = std::process::Command::new("xdg-open");
        command.arg(if !select || path.is_dir() {
            path
        } else {
            path.parent().unwrap_or(path)
        });
    }
    // Explorer answers 1 when it opened: what counts is that it started.
    command
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .spawn()
        .map(drop)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn s(a: &[&str]) -> Vec<String> {
        a.iter().map(|x| (*x).to_owned()).collect()
    }

    #[test]
    fn the_shell_asks_git_for_five_things_and_no_other() {
        assert_eq!(
            git_allowed(&s(&["branch", "--list", "--format=%(refname:short)"]), &[]),
            Ok(true)
        );
        assert_eq!(
            git_allowed(
                &s(&["branch", "--list", "--remotes", "--format=%(refname:short)"]),
                &[]
            ),
            Ok(true)
        );
        assert_eq!(
            git_allowed(&s(&["diff", "--shortstat", "HEAD"]), &[]),
            Ok(true)
        );
        assert_eq!(
            git_allowed(
                &s(&["rev-parse", "--show-toplevel", "--abbrev-ref", "HEAD"]),
                &[]
            ),
            Ok(true)
        );
        assert_eq!(
            git_allowed(&s(&["worktree", "add", "C:/w/fix", "fix"]), &[]),
            Ok(false)
        );
        assert_eq!(
            git_allowed(&s(&["worktree", "add", "-b", "fix", "C:/w/fix"]), &[]),
            Ok(false)
        );
        // Nothing that deletes, rewrites or reaches out; no option smuggled in as a folder or a branch.
        for bad in [
            &["push"][..],
            &["worktree", "add", "--force", "x"],
            &["worktree", "add", "-b", "-f", "x"],
            &["branch", "-D", "main"],
            &["branch", "--list"],
            &["diff", "--shortstat"],
            &["diff", "--shortstat", "HEAD", "--output=x"],
            &["diff", "--shortstat", "main"],
            &["diff", "HEAD"],
            &[],
        ] {
            assert!(
                git_allowed(&s(bad), &[])
                    .unwrap_err()
                    .contains("worktree add"),
                "{bad:?}"
            );
        }
        assert!(
            git(
                "Z:/no/such/folder",
                &s(&["branch", "--list", "--format=%(refname:short)"])
            )
            .unwrap_err()
            .contains("not a folder")
        );
    }

    #[test]
    fn what_git_may_remove_never_comes_from_the_copy() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("config-ade.toml");
        std::fs::write(
            &file,
            "[[sessions]]\nname = \"a\"\ndir = \"C:/w/fix\"\nbranch = \"fix\"\nworktree = true\n",
        )
        .unwrap();
        orrery_config::ade::keep(&file).unwrap();
        assert_eq!(made_worktrees(Some(file.clone())).len(), 1);
        let text = std::fs::read_to_string(&file).unwrap();
        let slip = format!("{text}[[sessions]]\nname = \"b\"\ndri = \"C:/w/fix\"\n");
        for bad in ["[[sessions]\n", "", slip.as_str()] {
            std::fs::write(&file, bad).unwrap();
            assert!(made_worktrees(Some(file.clone())).is_empty(), "{bad:?}");
        }
    }

    /// Audit A18: a session's worktree and branch are removed only when the person's file marks them Orrery's, never
    /// forced, and never a folder another session uses.
    #[test]
    fn only_a_worktree_orrery_made_is_removed_and_its_branch_deleted_unforced() {
        use orrery_config::ade::Session;
        let session = |name: &str, dir: &str, branch: Option<&str>, worktree: bool| Session {
            name: name.into(),
            dir: Some(dir.into()),
            branch: branch.map(Into::into),
            worktree,
            ..Session::default()
        };
        let made = made_of(&[
            session("a", "C:/w/fix", Some("fix"), true),
            session("b", "C:/w/other", Some("other"), false),
        ]);
        assert_eq!(made, [("C:/w/fix".to_owned(), "fix".to_owned())]);
        assert_eq!(
            git_allowed(&s(&["worktree", "remove", "C:\\w\\fix\\"]), &made),
            Ok(false),
            "the same folder, either slash"
        );
        assert_eq!(git_allowed(&s(&["branch", "-d", "fix"]), &made), Ok(false));
        for bad in [
            &["worktree", "remove", "C:/w/other"][..],
            &["branch", "-d", "other"],
            &["worktree", "remove", "C:/w/fix", "--force"],
            &["worktree", "remove", "--force", "C:/w/fix"],
            &["branch", "-D", "fix"],
        ] {
            assert!(git_allowed(&s(bad), &made).is_err(), "{bad:?}");
        }
        assert!(
            git_allowed(&s(&["worktree", "remove", "C:/w/other"]), &made)
                .unwrap_err()
                .contains("git worktree remove")
        );
        // Another session in the same folder: nothing is removed from under it.
        assert!(
            made_of(&[
                session("a", "C:/w/fix", Some("fix"), true),
                session("c", "C:/w/fix", None, false)
            ])
            .is_empty()
        );
    }

    /// What Delete reads of a worktree before it asks, each exactly, and nothing near it.
    #[test]
    fn delete_may_look_at_a_worktree_and_nothing_more() {
        let status = [
            "status",
            "--porcelain=v1",
            "-z",
            "--branch",
            "--untracked-files=all",
            "--ignored=matching",
            "--ignore-submodules=none",
        ];
        let only = |tip: &str, but: &str| s(&["rev-list", "--count", tip, "--not", but]);
        let none = [
            "rev-list",
            "--count",
            "HEAD",
            "--not",
            "--branches",
            "--remotes",
            "--tags",
        ];
        for ok in [
            s(&["rev-parse", "--path-format=absolute", "--git-common-dir"]),
            s(&status),
            s(&["ls-files", "--", ".gitmodules"]),
            s(&none),
            only("refs/heads/fix/login", "HEAD"),
        ] {
            assert_eq!(git_allowed(&ok, &[]), Ok(true), "{ok:?}");
        }
        for bad in [
            s(&["rev-parse", "--git-common-dir"]),
            s(&status[..6]),
            s(&["status"]),
            s(&["ls-files"]),
            s(&["ls-files", "--", "."]),
            s(&none[..6]),
            only("HEAD", "HEAD"),
            only("refs/heads/fix", "main"),
            only("refs/heads/fix", "--all"),
            only("refs/heads/", "HEAD"),
            only("refs/heads/-x", "HEAD"),
            only("--output=x", "HEAD"),
        ] {
            let why = git_allowed(&bad, &[]).unwrap_err();
            assert!(why.contains("rev-list --count"), "{bad:?}: {why}");
        }
    }

    /// A repository in `at` with a worktree `fix` beside it that holds `src/a.txt`; answers the worktree.
    fn worktree(at: &Path) -> PathBuf {
        let repo = at.join("repo");
        std::fs::create_dir_all(repo.join("src")).unwrap();
        std::fs::write(repo.join("src/a.txt"), "a").unwrap();
        std::fs::write(repo.join(".gitignore"), "*.exe\n/ignored\n").unwrap();
        for args in [
            &["init", "-q"][..],
            &["add", "."],
            &[
                "-c",
                "user.name=t",
                "-c",
                "user.email=t@t",
                "-c",
                "commit.gpgsign=false",
                "commit",
                "-qm",
                "a",
            ],
            &["worktree", "add", "-q", "-b", "fix", "../fix"],
        ] {
            assert!(ran(&repo, args), "{args:?}");
        }
        at.join("fix")
    }

    fn ran(folder: &Path, args: &[&str]) -> bool {
        let out = std::process::Command::new("git")
            .arg("-C")
            .arg(folder)
            .args(args)
            .output()
            .unwrap();
        eprintln!("{args:?}: {}", String::from_utf8_lossy(&out.stderr));
        out.status.success()
    }

    /// `git worktree remove` as the shell asks for it, of a worktree Orrery made.
    fn removed(dir: &Path) -> Result<Value, String> {
        let name = dir.to_string_lossy().into_owned();
        let repo = dir.with_file_name("repo");
        git_in(
            &repo.to_string_lossy(),
            &s(&["worktree", "remove", &name]),
            &[(name.clone(), "fix".into())],
        )
    }

    /// `mklink /J`: git empties the folder behind it. One inside the worktree (pnpm's) keeps nothing.
    #[cfg(windows)]
    #[test]
    fn a_junction_to_a_folder_outside_keeps_the_worktree() {
        let tmp = tempfile::tempdir().unwrap();
        let dir = worktree(tmp.path());
        let link = |at: &Path, to: &Path| {
            let made = std::process::Command::new("cmd")
                .args(["/C", "mklink", "/J"])
                .args([at, to])
                .output()
                .unwrap();
            assert!(made.status.success(), "{made:?}");
        };
        let outside = tmp.path().join("other");
        std::fs::create_dir_all(&outside).unwrap();
        std::fs::create_dir_all(dir.join("ignored")).unwrap();
        std::fs::write(outside.join("kept.txt"), "k").unwrap();
        link(&dir.join("ignored").join("in"), &dir.join("src"));
        assert_eq!(inside(&dir), Ok((None, true)));
        let out = dir.join("ignored").join("out");
        link(&out, &outside);
        assert_eq!(
            inside(&dir),
            Ok((Some(Held::Link("ignored/out".into())), true))
        );
        assert!(
            removed(&dir)
                .unwrap_err()
                .contains("ignored/out in it leads")
        );
        assert!(outside.join("kept.txt").exists());
        assert!(dir.join("src/a.txt").exists());
        std::fs::remove_dir(&out).unwrap();
        assert_eq!(removed(&dir).unwrap()["code"], 0);
        assert!(!dir.exists());
    }

    /// Git says "ignored folder" of a clone in one, and nothing of the work in it.
    #[test]
    fn a_repository_in_an_ignored_folder_keeps_the_worktree() {
        let tmp = tempfile::tempdir().unwrap();
        let dir = worktree(tmp.path());
        let nested = dir.join("ignored").join("clone");
        std::fs::create_dir_all(&nested).unwrap();
        assert!(ran(&nested, &["init", "-q"]));
        let why = removed(&dir).unwrap_err();
        assert!(why.contains("ignored/clone in it is a repository"), "{why}");
        assert!(nested.join(".git").exists());
    }

    /// Edits to a file git was told not to look at are in no `status`; a sparse checkout's files are not there to lose.
    #[test]
    fn a_file_git_does_not_look_at_is_counted_while_it_is_there() {
        let tmp = tempfile::tempdir().unwrap();
        let dir = worktree(tmp.path());
        let unseen = || {
            let v = worktree_holds(&dir.to_string_lossy(), &[]).unwrap();
            assert_eq!(v["made"], false);
            v["unseen"].clone()
        };
        assert_eq!(unseen(), 0);
        assert!(ran(&dir, &["update-index", "--skip-worktree", "src/a.txt"]));
        assert!(ran(
            &dir,
            &["update-index", "--assume-unchanged", ".gitignore"]
        ));
        assert_eq!(unseen(), 2);
        std::fs::remove_file(dir.join("src/a.txt")).unwrap();
        assert_eq!(unseen(), 1);
    }

    /// `status.showUntrackedFiles = no` hides new files from git's own check too.
    #[test]
    fn a_new_file_keeps_the_worktree_whatever_the_persons_setting() {
        let tmp = tempfile::tempdir().unwrap();
        let dir = worktree(tmp.path());
        assert!(ran(&dir, &["config", "status.showUntrackedFiles", "no"]));
        std::fs::write(dir.join("new.txt"), "n").unwrap();
        let said = removed(&dir).unwrap();
        assert_ne!(said["code"], 0, "{said}");
        assert!(dir.join("new.txt").exists());
    }

    /// A long `status` is cut at a whole line, says so, and its sum still tells two of them apart.
    #[test]
    fn a_long_status_is_cut_and_summed_whole() {
        let tmp = tempfile::tempdir().unwrap();
        let dir = worktree(tmp.path());
        let status = || {
            let args = s(&[
                "status",
                "--porcelain=v1",
                "-z",
                "--branch",
                "--untracked-files=all",
                "--ignored=matching",
                "--ignore-submodules=none",
            ]);
            git_in(&dir.to_string_lossy(), &args, &[]).unwrap()
        };
        let clean = status();
        assert_eq!(clean["more"], false);
        std::fs::write(dir.join("b.txt"), "b").unwrap();
        assert_ne!(status()["sum"], clean["sum"]);
        assert_eq!(whole_fields(b"?? a\0?? b\0", 10), b"?? a\0?? b\0");
        assert_eq!(whole_fields(b"?? a\0?? b\0", 9), b"?? a\0");
        assert_eq!(whole_fields(b"?? a\0", 3), b"");
    }

    /// `program` running in `at` until it is dropped.
    #[cfg(windows)]
    struct Runs {
        child: std::process::Child,
        // Kept open: what it writes next goes nowhere, quietly.
        _said: std::io::BufReader<std::process::ChildStdout>,
    }
    #[cfg(windows)]
    impl Runs {
        fn new(program: &Path, at: &Path) -> Self {
            use std::io::BufRead as _;
            let mut child = std::process::Command::new(program)
                .args(["/Q", "/K", "echo ready"])
                .current_dir(at)
                .stdin(std::process::Stdio::piped())
                .stdout(std::process::Stdio::piped())
                .spawn()
                .unwrap();
            // It holds its folder once it says so; then it waits for a line.
            let mut said = std::io::BufReader::new(child.stdout.take().unwrap());
            said.read_line(&mut String::new()).unwrap();
            Self { child, _said: said }
        }
    }
    #[cfg(windows)]
    impl Drop for Runs {
        fn drop(&mut self) {
            self.child.kill().unwrap();
            self.child.wait().unwrap();
        }
    }

    /// What git would find out halfway, after deleting other files, is known before it starts.
    #[cfg(windows)]
    #[test]
    fn a_folder_in_use_is_not_touched() {
        use std::os::windows::fs::OpenOptionsExt as _;
        let tmp = tempfile::tempdir().unwrap();
        let dir = worktree(tmp.path());
        let file = dir.join("src").join("a.txt");
        let refused_for = |at: &Path| {
            let why = free(&dir).expect_err("in use");
            let named = json!(format!("a program still uses {}", at.display()));
            assert!(why.contains(&named.to_string()), "{why}");
            assert_eq!(std::fs::read_to_string(&file).unwrap(), "a", "whole");
        };
        let cmd = PathBuf::from(std::env::var("ComSpec").unwrap());
        for at in [&dir, &dir.join("src")] {
            let runs = Runs::new(&cmd, at);
            refused_for(at);
            drop(runs);
            assert_eq!(free(&dir), Ok(()), "free once it ended");
        }
        // A program of the worktree's own that runs elsewhere: a rename of the folder would pass.
        let own = dir.join("src").join("own.exe");
        std::fs::copy(&cmd, &own).unwrap();
        let runs = Runs::new(&own, tmp.path());
        refused_for(&own);
        drop(runs);
        assert_eq!(free(&dir), Ok(()));
        // As the C runtime opens a file: others may read and write it, not delete it.
        let open = std::fs::OpenOptions::new()
            .read(true)
            .share_mode(3)
            .open(&file)
            .unwrap();
        refused_for(&file);
        drop(open);
        assert_eq!(free(&dir), Ok(()));
    }

    /// The node's own watches on a worktree (the folder, a file in it) do not keep it, nor does a running program whose
    /// file has another name elsewhere (pnpm's store): git removes it all the same.
    #[cfg(windows)]
    #[test]
    fn a_watched_folder_is_free() {
        use notify::Watcher as _;
        let tmp = tempfile::tempdir().unwrap();
        let dir = worktree(tmp.path());
        let mut folder = notify::recommended_watcher(|_| {}).unwrap();
        folder
            .watch(&dir, notify::RecursiveMode::Recursive)
            .unwrap();
        let mut file = notify::recommended_watcher(|_| {}).unwrap();
        file.watch(
            &dir.join("src").join("a.txt"),
            notify::RecursiveMode::NonRecursive,
        )
        .unwrap();
        assert!(std::fs::rename(&dir, tmp.path().join("aside")).is_err());
        let linked = dir.join("src").join("linked.exe");
        std::fs::copy(std::env::var("ComSpec").unwrap(), &linked).unwrap();
        std::fs::hard_link(&linked, tmp.path().join("store.exe")).unwrap();
        let _runs = Runs::new(&linked, tmp.path());
        assert_eq!(free(&dir), Ok(()));
        let args = ["worktree", "remove", &dir.to_string_lossy()];
        assert!(ran(&tmp.path().join("repo"), &args));
        assert!(!dir.exists());
    }

    #[test]
    fn each_command_says_what_it_takes() {
        assert_eq!(
            request("fs.mkdir", &s(&["C:/w/a"]), "C:/w").unwrap()["t"],
            "view.mkdir"
        );
        assert_eq!(
            request("fs.remove", &s(&["C:/w/a"]), "C:/w").unwrap()["cwd"],
            "C:/w"
        );
        let r = request("fs.rename", &s(&["C:/w/a", "C:/w/b"]), "C:/w").unwrap();
        assert_eq!(
            (r["from"].as_str(), r["to"].as_str()),
            (Some("C:/w/a"), Some("C:/w/b"))
        );
        assert!(
            request("fs.mkdir", &[], "C:/w")
                .unwrap_err()
                .contains("takes one path")
        );
        assert!(
            request("fs.remove", &s(&["a", "b"]), "C:/w")
                .unwrap_err()
                .contains("takes one path")
        );
        assert!(
            request("fs.remove", &s(&[" "]), "C:/w")
                .unwrap_err()
                .contains("takes one path")
        );
        assert_eq!(
            request("fs.trash", &s(&["C:/w/a"]), "C:/w").unwrap()["t"],
            "view.trash"
        );
        assert!(
            request("fs.trash", &[], "C:/w")
                .unwrap_err()
                .contains("takes one path")
        );
        assert!(
            request("fs.rename", &s(&["a"]), "C:/w")
                .unwrap_err()
                .contains("new path")
        );
        assert!(
            request("fs.copy", &s(&["a"]), "C:/w")
                .unwrap_err()
                .contains("not an fs command")
        );
        assert!(
            reveal(&[], "C:/w", crate::machines::LOCAL, true)
                .unwrap_err()
                .contains("takes one path")
        );
    }

    /// Audit B18: the trash is this computer's; an agent on another machine is told to delete for good instead.
    #[test]
    fn the_trash_is_this_computers_only() {
        assert!(trash_here("fs.trash", crate::machines::LOCAL).is_ok());
        assert!(trash_here("fs.remove", "box").is_ok());
        assert!(
            trash_here("fs.trash", "box")
                .unwrap_err()
                .contains("fs.remove")
        );
    }

    #[test]
    fn go_to_lists_only_the_workspace_or_an_open_agents_folder() {
        let local = crate::machines::LOCAL;
        let tabs = json!([
            { "kind": "agent", "cwd": "/w/shop", "machine": local },
            { "kind": "agent", "cwd": "/srv/api", "machine": "box" },
            { "kind": "view", "cwd": "/w/views", "machine": local },
        ]);
        let ws = Path::new("/w/home");
        assert!(files_allowed("/w/shop", local, ws, &tabs).is_ok());
        assert!(files_allowed("/w/shop/", local, ws, &tabs).is_ok());
        assert!(files_allowed("/w/home", local, ws, &tabs).is_ok());
        assert!(files_allowed("/srv/api", "box", ws, &tabs).is_ok());
        // The workspace is this computer's; a folder is the machine's it is open on.
        assert!(
            files_allowed("/w/home", "box", ws, &tabs)
                .unwrap_err()
                .contains("refused")
        );
        assert!(files_allowed("/srv/api", local, ws, &tabs).is_err());
        assert!(files_allowed("/w/views", local, ws, &tabs).is_err());
        assert!(files_allowed("/", local, ws, &tabs).is_err());
        assert!(files_allowed("", local, ws, &tabs).is_err());
    }

    #[test]
    fn a_path_is_a_saved_sessions_folder_or_an_open_terminals_and_nothing_inside_or_above() {
        let local = crate::machines::LOCAL;
        let own = s(&["/w/shop"]);
        let tabs = json!([
            { "kind": "agent", "terminal": "t-01", "cwd": "/w/api", "machine": local },
            { "kind": "agent", "terminal": "t-02", "cwd": "/w/home" },
            { "kind": "agent", "terminal": "box/t-01", "cwd": "/srv/far", "machine": "box" },
            { "kind": "view", "terminal": "t-03", "cwd": "/w/views", "machine": local },
            // A tab with no terminal: nothing runs there.
            { "kind": "agent", "terminal": "", "cwd": "/w/stopped", "machine": local },
            { "kind": "agent", "cwd": "/w/never", "machine": local },
        ]);
        for ok in ["/w/shop", "/w/api", "/w/home"] {
            assert!(working_folder(ok, &own, &tabs).is_some(), "{ok}");
        }
        for no in [
            "/w/shop/src",
            "/w/api/node_modules/x",
            "/w",
            "/",
            "",
            "/w/shop/..",
            "/w/shop/../shop",
            "/w/shopping",
            "/srv/far",
            "/w/views",
            "/w/stopped",
            "/w/never",
            "shop",
        ] {
            assert_eq!(working_folder(no, &own, &tabs), None, "{no}");
        }
        // Nothing saved and nothing open: nothing fits.
        assert_eq!(working_folder("/w/shop", &[], &json!(null)), None);
    }

    #[test]
    fn the_folder_passed_on_is_the_stored_one_not_the_callers_text() {
        let own = s(&["C:/w/shop"]);
        let tabs = json!([{ "kind": "agent", "terminal": "t-01", "cwd": "/w/api" }]);
        assert_eq!(
            working_folder("C:\\w\\shop\\", &own, &tabs).as_deref(),
            Some("C:/w/shop")
        );
        assert_eq!(
            working_folder("/w/api///", &own, &tabs).as_deref(),
            Some("/w/api")
        );
        #[cfg(windows)]
        assert_eq!(
            working_folder("c:/W/SHOP", &own, &tabs).as_deref(),
            Some("C:/w/shop")
        );
        // A saved session's folder comes before an open terminal's spelling of it.
        let both = json!([{ "kind": "agent", "terminal": "t-01", "cwd": "C:\\w\\shop" }]);
        assert_eq!(
            working_folder("C:\\w\\shop", &own, &both).as_deref(),
            Some("C:/w/shop")
        );
    }

    #[test]
    fn a_workspace_rows_folder_does_not_count() {
        let dir = tempfile::tempdir().unwrap();
        let mine = dir.path().join("config-ade.toml");
        std::fs::write(
            &mine,
            "[[sessions]]\nname = \"a\"\ndir = \"/w/mine\"\n\n[[sessions]]\nname = \"far\"\ndir = \"/srv/far\"\nmachine = \"box\"\n\n[[sessions]]\nname = \"home\"\n",
        )
        .unwrap();
        // A repository's own file, in force: its folder is trusted for this process, with nothing read from a home.
        let repo = dir.path().join("repo");
        let theirs = orrery_config::ade::workspace_path(&repo);
        std::fs::create_dir_all(theirs.parent().unwrap()).unwrap();
        let saved = |file: Option<&Path>| crate::sessions::saved(file, &repo);
        orrery_config::ade::trust_in_process(&repo);
        assert!(!saved(Some(&mine)).theirs, "no file of the repository yet");
        std::fs::write(&theirs, "[[sessions]]\nname = \"b\"\ndir = \"/w/theirs\"\n").unwrap();
        let got = saved(Some(&mine));
        assert!(got.theirs, "the list shown is the repository's");
        assert_eq!(
            got.folders,
            ["/w/mine"],
            "this computer's own rows with a folder, and no other"
        );
        assert_eq!(working_folder("/w/theirs", &got.folders, &json!([])), None);
        assert_eq!(working_folder("/srv/far", &got.folders, &json!([])), None);
        assert_eq!(
            working_folder("/w/mine", &got.folders, &json!([])).as_deref(),
            Some("/w/mine")
        );
        // A file that does not parse, or is not there, names no folder.
        std::fs::write(&mine, "[[sessions]\n").unwrap();
        assert!(saved(Some(&mine)).folders.is_empty());
        assert!(
            saved(Some(&dir.path().join("gone.toml")))
                .folders
                .is_empty()
        );
        assert!(saved(None).folders.is_empty());
    }

    /// Files' `view.list` / `view.read` as the node answers them (its own `Views`, policy and all), for an extension
    /// with `[requires] read` and `write = ["workspace"]`; `ws` are the node's workspaces (its terminals' folders).
    fn node_answer(request: Value, ws: &[std::path::PathBuf]) -> Result<Value, String> {
        use orrery_transport::view::{ViewFailure, Views};
        let manifest = orrery_ext_api::ExtensionManifest::from_toml_str(
            "[extension]\napi = \"orrery-ext/2\"\nid = \"files\"\nversion = \"0.1.0\"\nruntime = \"none\"\n\n[requires]\nread = [\"workspace\"]\nwrite = [\"workspace\"]\n\n[surface.tree]\nentry = \"views/tree.tsx\"\n",
            "orrery.toml",
        )
        .unwrap();
        let views = std::sync::Arc::new(Views::new(std::sync::Arc::new(move |_: &str| {
            Ok(manifest.clone())
        })));
        let mut request = request;
        request["ext"] = json!("files");
        request["surface"] = json!("tree");
        let rt = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .unwrap();
        rt.block_on(views.answer(&request, ws, None))
            .map_err(|e| match e {
                ViewFailure::Refused(r) => format!("refused: {r}"),
                ViewFailure::Error(e) | ViewFailure::Missing(e) => e,
            })
    }

    /// A session in a folder far from the workspace: its terminal's folder is one of the node's workspaces, so Files
    /// lists and reads there (with backslashes, spaces and accents); a folder no terminal runs in is refused.
    #[test]
    fn a_sessions_folder_outside_the_workspace_is_listed_while_its_terminal_runs() {
        let tmp = tempfile::tempdir().unwrap();
        let session = tmp.path().join("other place").join("é dir");
        std::fs::create_dir_all(session.join("src")).unwrap();
        std::fs::write(session.join("src").join("a b.md"), "# hé\n").unwrap();
        let shown = session.to_string_lossy().into_owned();
        let ws = [session.clone()];
        let list = node_answer(
            json!({ "t": "view.list", "path": format!("{shown}{}src", std::path::MAIN_SEPARATOR) }),
            &ws,
        )
        .unwrap();
        assert_eq!(list["entries"][0]["name"], "a b.md");
        let read = node_answer(json!({ "t": "view.read", "path": session.join("src").join("a b.md").to_string_lossy() }), &ws).unwrap();
        assert_eq!(read["text"], "# hé\n");
        // Its terminal gone (a stopped session): the node no longer counts the folder.
        let refused = node_answer(
            json!({ "t": "view.list", "path": shown }),
            &[tmp.path().join("elsewhere")],
        )
        .unwrap_err();
        assert!(refused.starts_with("refused:"), "{refused}");
    }

    /// A folder that is a link (a junction on Windows, `mklink /J`; a symlink elsewhere) is listed as a folder: the
    /// tree opens it. Listed as a file, a double press reads it as text and fails.
    #[test]
    fn a_linked_folder_is_listed_as_a_folder() {
        let tmp = tempfile::tempdir().unwrap();
        let root = tmp.path().join("work");
        let target = root.join("real");
        std::fs::create_dir_all(&target).unwrap();
        std::fs::write(target.join("x.ts"), "x").unwrap();
        let link = root.join("linked");
        #[cfg(windows)]
        let made = std::process::Command::new("cmd")
            .args(["/C", "mklink", "/J"])
            .arg(&link)
            .arg(&target)
            .output()
            .is_ok_and(|o| o.status.success());
        #[cfg(unix)]
        let made = std::os::unix::fs::symlink(&target, &link).is_ok();
        if !made {
            eprintln!("SKIPPED: no link could be made here");
            return;
        }
        let list = node_answer(
            json!({ "t": "view.list", "path": root.to_string_lossy() }),
            &[root.clone()],
        )
        .unwrap();
        let linked = list["entries"]
            .as_array()
            .unwrap()
            .iter()
            .find(|e| e["name"] == "linked")
            .cloned()
            .unwrap();
        assert_eq!(linked["dir"], true, "{list}");
    }

    /// A Markdown file saved in a Windows code page (an `é` as one byte) opens: shown as text, not refused.
    #[test]
    fn a_file_that_is_not_utf8_still_opens() {
        let tmp = tempfile::tempdir().unwrap();
        let path = tmp.path().join("notes.md");
        std::fs::write(&path, b"# Caf\xe9\n").unwrap();
        let read = node_answer(
            json!({ "t": "view.read", "path": path.to_string_lossy() }),
            &[tmp.path().to_path_buf()],
        );
        let read = read.unwrap();
        assert_eq!(read["text"], "# Caf\u{FFFD}\n");
        assert_eq!(read["lossy"], true);
    }

    /// Saving it is refused: text from a view is UTF-8 and would re-encode the file.
    #[test]
    fn a_file_that_is_not_utf8_is_never_saved_over() {
        let tmp = tempfile::tempdir().unwrap();
        let path = tmp.path().join("notes.md");
        std::fs::write(&path, b"# Caf\xe9\n").unwrap();
        let ws = [tmp.path().to_path_buf()];
        let why = node_answer(
            json!({ "t": "view.write", "path": path.to_string_lossy(), "text": "# Cafe\n" }),
            &ws,
        )
        .unwrap_err();
        assert!(why.starts_with("Not UTF-8: "), "{why}");
        assert!(
            why.contains("read-only so saving does not damage it"),
            "{why}"
        );
        assert_eq!(std::fs::read(&path).unwrap(), b"# Caf\xe9\n");
        // A UTF-8 file still saves.
        let ok = tmp.path().join("ok.md");
        std::fs::write(&ok, "a").unwrap();
        node_answer(
            json!({ "t": "view.write", "path": ok.to_string_lossy(), "text": "b" }),
            &ws,
        )
        .unwrap();
        assert_eq!(std::fs::read_to_string(&ok).unwrap(), "b");
    }

    #[test]
    fn reveal_is_this_computers_and_inside_the_folder() {
        let tmp = tempfile::tempdir().unwrap();
        let root = tmp.path().join("work");
        std::fs::create_dir_all(root.join("src")).unwrap();
        std::fs::create_dir_all(tmp.path().join("other")).unwrap();
        let cwd = root.to_string_lossy().into_owned();
        assert!(
            reveal(&s(&["src"]), &cwd, "box", false)
                .unwrap_err()
                .contains("runs on box")
        );
        assert!(reveal_target(&root, Path::new("src")).is_ok());
        assert!(reveal_target(&root, &root).is_ok());
        assert!(
            reveal_target(&root, Path::new("../other"))
                .unwrap_err()
                .contains("outside")
        );
        assert!(
            reveal_target(&root, &tmp.path().join("other"))
                .unwrap_err()
                .contains("outside")
        );
        assert!(
            reveal_target(&root, Path::new("gone"))
                .unwrap_err()
                .contains("cannot be reached")
        );
    }

    /// S3: a view's `open` of a program or a shortcut is refused with "Reveal it instead"; a document is not.
    #[test]
    fn a_view_cannot_open_a_program_only_reveal_it() {
        let tmp = tempfile::tempdir().unwrap();
        let cwd = tmp.path().to_string_lossy().into_owned();
        let doc = tmp.path().join("notes.md");
        std::fs::write(&doc, "a").unwrap();
        assert!(!runs_when_opened(&doc));
        #[cfg(windows)]
        let programs = [
            "setup.exe",
            "run.BAT",
            "x.cmd",
            "link.lnk",
            "site.url",
            "app.hta",
            "s.scr",
            "i.msi",
            "p.ps1",
        ];
        #[cfg(unix)]
        let programs = {
            use std::os::unix::fs::PermissionsExt as _;
            let tool = tmp.path().join("tool");
            std::fs::write(&tool, "#!/bin/sh\n").unwrap();
            std::fs::set_permissions(&tool, std::fs::Permissions::from_mode(0o755)).unwrap();
            [
                if cfg!(target_os = "macos") {
                    "x.command"
                } else {
                    "x.desktop"
                },
                "tool",
            ]
        };
        for p in programs {
            let path = tmp.path().join(p);
            if !path.exists() {
                std::fs::write(&path, "").unwrap();
            }
            assert!(runs_when_opened(&path), "{p}");
            let err = reveal(&s(&[p]), &cwd, crate::machines::LOCAL, false).unwrap_err();
            assert!(err.contains("Reveal it instead"), "{p}: {err}");
        }
    }
}

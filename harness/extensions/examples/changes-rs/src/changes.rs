//! What the Changes view knows, apart from drawing: parse git's output, load a folder's changes and branch, stage a
//! file, open one (the shell's `open-file`, which the Files extension answers). The port of
//! `../changes/views/changes.ts`. The git runs and the open take the runner as an argument, so the tests answer them.

use orrery_view::{ExecResult, Outcome, Value};
use std::collections::{HashMap, HashSet};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Modified,
    Added,
    Deleted,
    Renamed,
    Copied,
    Type,
    Untracked,
    Conflict,
}

impl Kind {
    fn from_code(c: u8) -> Option<Kind> {
        Some(match c {
            b'M' => Kind::Modified,
            b'A' => Kind::Added,
            b'D' => Kind::Deleted,
            b'R' => Kind::Renamed,
            b'C' => Kind::Copied,
            b'T' => Kind::Type,
            _ => return None,
        })
    }

    /// Its tone (`@getorrery/app/ui`'s tokens): a copy reads as added, a type change as modified.
    pub fn tone(self) -> &'static str {
        match self {
            Kind::Modified | Kind::Type => "at",
            Kind::Added | Kind::Untracked | Kind::Copied => "ok",
            Kind::Deleted | Kind::Conflict => "er",
            Kind::Renamed => "ch",
        }
    }

    pub fn mark(self) -> &'static str {
        match self {
            Kind::Modified => "M",
            Kind::Added => "A",
            Kind::Deleted => "D",
            Kind::Renamed => "R",
            Kind::Copied => "C",
            Kind::Type => "T",
            Kind::Untracked => "?",
            Kind::Conflict => "U",
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Entry {
    pub path: String,
    /// The path before a rename or copy.
    pub from: Option<String>,
    pub kind: Kind,
}

/// Line counts; `None` for a binary file.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Counts {
    pub added: Option<u64>,
    pub deleted: Option<u64>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct FileChange {
    pub entry: Entry,
    /// `None` when git did not count it (an untracked file).
    pub counts: Option<Counts>,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Changes {
    pub staged: Vec<FileChange>,
    pub unstaged: Vec<FileChange>,
    /// The branch checked out, or the short sha of a detached HEAD; empty until read.
    pub branch: String,
}

/// Why the changes could not be read, and what to do.
#[derive(Clone, Debug, PartialEq)]
pub struct Problem {
    pub why: String,
    pub fix: String,
}

const CONFLICTS: [&str; 7] = ["DD", "AU", "UD", "UA", "DU", "AA", "UU"];

/// `git status --porcelain=v1 -z`: `XY path\0`, and for a rename or copy `XY to\0from\0`.
pub fn parse_status(z: &str) -> (Vec<Entry>, Vec<Entry>) {
    let (mut staged, mut unstaged) = (Vec::new(), Vec::new());
    let mut fields = z.split('\0');
    while let Some(f) = fields.next() {
        // The empty tail after the last \0; `get` also skips a field that is not `XY path`.
        let (Some(xy), Some(path)) = (f.get(..2), f.get(3..)) else {
            continue;
        };
        if path.is_empty() {
            continue;
        }
        let path = path.to_owned();
        match xy {
            "??" => unstaged.push(Entry {
                path,
                from: None,
                kind: Kind::Untracked,
            }),
            "!!" => {}
            _ if CONFLICTS.contains(&xy) => unstaged.push(Entry {
                path,
                from: None,
                kind: Kind::Conflict,
            }),
            _ => {
                let [x, y] = [xy.as_bytes()[0], xy.as_bytes()[1]];
                let from = if x == b'R' || x == b'C' {
                    fields.next().map(str::to_owned)
                } else {
                    None
                };
                if let Some(kind) = Kind::from_code(x) {
                    staged.push(Entry {
                        path: path.clone(),
                        from,
                        kind,
                    });
                }
                if let Some(kind) = Kind::from_code(y) {
                    unstaged.push(Entry {
                        path,
                        from: None,
                        kind,
                    });
                }
            }
        }
    }
    (staged, unstaged)
}

/// `git diff [--cached] --numstat -z`: `A\tD\tpath\0`, a rename `A\tD\t\0from\0to\0`, a binary `-\t-\t…`. Keyed by
/// the new path.
pub fn parse_numstat(z: &str) -> HashMap<String, Counts> {
    let mut out = HashMap::new();
    let mut fields = z.split('\0');
    while let Some(f) = fields.next() {
        let mut parts = f.splitn(3, '\t');
        let (Some(a), Some(d), Some(path)) = (parts.next(), parts.next(), parts.next()) else {
            continue;
        };
        let n = |s: &str| {
            if s == "-" {
                Some(None)
            } else {
                s.parse::<u64>().ok().map(Some)
            }
        };
        let (Some(added), Some(deleted)) = (n(a), n(d)) else {
            continue;
        };
        let path = if path.is_empty() {
            fields.next(); // from, then to
            fields.next().unwrap_or_default()
        } else {
            path
        };
        out.insert(path.to_owned(), Counts { added, deleted });
    }
    out
}

pub fn combine(
    (staged, unstaged): (Vec<Entry>, Vec<Entry>),
    unstaged_counts: &HashMap<String, Counts>,
    staged_counts: &HashMap<String, Counts>,
) -> Changes {
    let with = |e: Entry, counts: &HashMap<String, Counts>| FileChange {
        counts: counts.get(&e.path).copied(),
        entry: e,
    };
    Changes {
        staged: staged.into_iter().map(|e| with(e, staged_counts)).collect(),
        unstaged: unstaged
            .into_iter()
            .map(|e| with(e, unstaged_counts))
            .collect(),
        branch: String::new(),
    }
}

/// A row's end, as Row's `trailing` spans: `+8` added, ` -3` deleted, `new` untracked, `bin` binary; none for 0/0.
pub fn trailing(c: &FileChange) -> Vec<(String, &'static str)> {
    match c.counts {
        None if c.entry.kind == Kind::Untracked => vec![("new".into(), "d")],
        None => vec![],
        Some(Counts {
            added: Some(a),
            deleted,
        }) => {
            let mut out = vec![];
            if a > 0 {
                out.push((format!("+{a}"), "ok"));
            }
            if let Some(d @ 1..) = deleted {
                out.push((format!(" -{d}"), "er"));
            }
            out
        }
        Some(_) => vec![("bin".into(), "d")],
    }
}

/// The header's right end: `main · 5 files `.
pub fn head_text(branch: &str, files: usize) -> String {
    format!(
        "{branch} · {files} file{} ",
        if files == 1 { "" } else { "s" }
    )
}

/// What to show for a git run that failed, or a call the node did not run; `None` when it succeeded.
pub fn failure(r: &Outcome<ExecResult>) -> Option<Problem> {
    let p = |why: &str, fix: &str| {
        Some(Problem {
            why: why.into(),
            fix: fix.into(),
        })
    };
    match r {
        Outcome::Refused { why, fix } => p(why, fix),
        Outcome::Error(e) => p(
            e,
            "Check that the machine is connected, then press r to try again.",
        ),
        Outcome::Ok(r) if r.code == 0 => None,
        Outcome::Ok(r) => {
            let stderr = r.stderr.trim();
            if stderr.to_lowercase().contains("not a git repository") {
                p(
                    "This folder is not a git repository.",
                    "Open an agent in a git repository, or run `git init` here.",
                )
            } else if stderr.is_empty() {
                p(
                    &format!("git exited with code {}.", r.code),
                    "Fix what git says, then press r.",
                )
            } else {
                p(stderr, "Fix what git says, then press r.")
            }
        }
    }
}

/// git reads that leave the index as it is.
const QUIET: &str = "--no-optional-locks";

/// Run the three git reads with `git` (a runner of `git <args>` in the folder) and put them together.
pub fn load(git: impl Fn(&[&str]) -> Outcome<ExecResult>) -> Result<Changes, Problem> {
    let read = |args: &[&str]| {
        let r = git(args);
        match failure(&r) {
            Some(p) => Err(p),
            None => Ok(r.ok().map(|r| r.stdout).unwrap_or_default()),
        }
    };
    // `--no-optional-locks`: a read never rewrites `.git/index`, which the panel's own watch of the folder
    // would hear as a change and read again, without end.
    let status = read(&[QUIET, "status", "--porcelain=v1", "-z"])?;
    let unstaged = read(&[QUIET, "diff", "--numstat", "-z"])?;
    let staged = read(&[QUIET, "diff", "--cached", "--numstat", "-z"])?;
    // `symbolic-ref` names an unborn branch too; it exits 1 on a detached HEAD, which shows its short sha.
    let branch = match git(&[QUIET, "symbolic-ref", "--short", "-q", "HEAD"]) {
        Outcome::Ok(r) if r.code == 1 => read(&[QUIET, "rev-parse", "--short", "HEAD"])?,
        r => match failure(&r) {
            Some(p) => return Err(p),
            None => r.ok().map(|r| r.stdout).unwrap_or_default(),
        },
    };
    Ok(Changes {
        branch: branch.trim().to_owned(),
        ..combine(
            parse_status(&status),
            &parse_numstat(&unstaged),
            &parse_numstat(&staged),
        )
    })
}

/// The repository's root (`git rev-parse --show-toplevel`): git's paths are relative to it, not to an agent's folder
/// in a subfolder. `None` when the read fails: the caller falls back to the folder.
pub fn root(git: impl Fn(&[&str]) -> Outcome<ExecResult>) -> Option<String> {
    match git(&[QUIET, "rev-parse", "--show-toplevel"]) {
        Outcome::Ok(r) if r.code == 0 => Some(r.stdout.trim().to_owned()).filter(|s| !s.is_empty()),
        _ => None,
    }
}

/// `git add -- <path>`, run at the repository's root: `--` so a path that starts with `-` is never read as a flag.
pub fn stage(git: impl Fn(&[&str]) -> Outcome<ExecResult>, path: &str) -> Result<(), Problem> {
    failure(&git(&["add", "--", path])).map_or(Ok(()), Err)
}

/// A git path under the repository's root as an absolute path.
pub fn absolute(cwd: &str, path: &str) -> String {
    format!("{}/{path}", cwd.trim_end_matches(['/', '\\']))
}

/// Open a file in the Files extension (`run` is the shell's command runner: `open-file <path> <cwd>`, the path from
/// the repository's `root`, the agent's folder as `cwd`); the words to notify when it cannot.
pub fn open(
    cwd: &str,
    root: &str,
    c: &FileChange,
    run: impl Fn(&str, &[&str]) -> Outcome<Value>,
) -> Option<String> {
    if c.entry.kind == Kind::Deleted {
        return Some(format!("{} is deleted: nothing to open", c.entry.path));
    }
    match run("open-file", &[&absolute(root, &c.entry.path), cwd]) {
        Outcome::Ok(_) => None,
        Outcome::Refused { why, fix } => Some(format!("{why} {fix}")),
        Outcome::Error(e) => Some(e),
    }
}

/// One line of a section: a folder (`▾ src/`) or a file. `name` is what the line shows after its indent.
#[derive(Clone, Debug, PartialEq)]
pub enum Row<'a> {
    Dir {
        /// `src/`, `src/ui/`: what folds it.
        key: String,
        name: String,
        depth: usize,
        open: bool,
    },
    File {
        change: &'a FileChange,
        name: String,
        depth: usize,
    },
}

/// A rename or copy reads `old → new`: file names in the tree (`tree`), whole paths flat.
fn named(c: &FileChange, name: &str, tree: bool) -> String {
    match &c.entry.from {
        Some(from) if tree => format!("{} → {name}", from.rsplit('/').next().unwrap_or(from)),
        Some(from) => format!("{from} → {name}"),
        None => name.to_owned(),
    }
}

/// Flat: one row per file, its whole path. Tree: a row per folder, its files under it by name, one depth per
/// folder; a folder whose key (`src/`, `src/ui/`) is in `folded` hides everything under it.
pub fn rows<'a>(files: &'a [FileChange], tree: bool, folded: &HashSet<String>) -> Vec<Row<'a>> {
    if !tree {
        return files
            .iter()
            .map(|c| Row::File {
                change: c,
                name: named(c, &c.entry.path, false),
                depth: 0,
            })
            .collect();
    }
    let mut sorted: Vec<(&FileChange, Vec<&str>)> = files
        .iter()
        // An untracked folder is one entry whose path ends in `/`: a leaf named `folder/`.
        .map(|c| (c, c.entry.path.trim_end_matches('/').split('/').collect()))
        .collect();
    sorted.sort_by(|a, b| a.1.cmp(&b.1));
    let mut out = Vec::new();
    let mut shown: &[&str] = &[]; // the folders the previous file sat in
    for (c, parts) in &sorted {
        let (file, dirs) = parts.split_last().expect("split yields one part at least");
        let same = dirs.iter().zip(shown).take_while(|(a, b)| a == b).count();
        let mut hidden = false;
        for d in 0..dirs.len() {
            let key = format!("{}/", dirs[..=d].join("/"));
            let open = !folded.contains(&key);
            if d >= same {
                out.push(Row::Dir {
                    name: format!("{}/", dirs[d]),
                    key,
                    depth: d,
                    open,
                });
            }
            if !open {
                hidden = true;
                break;
            }
        }
        shown = dirs;
        if !hidden {
            let slash = if c.entry.path.ends_with('/') { "/" } else { "" };
            out.push(Row::File {
                change: c,
                name: named(c, &format!("{file}{slash}"), true),
                depth: dirs.len(),
            });
        }
    }
    out
}

/// Row's `indent`: one cell, then two per folder above.
pub fn indent(r: &Row) -> usize {
    let (Row::Dir { depth, .. } | Row::File { depth, .. }) = r;
    1 + 2 * depth
}

/// Row's `glyph`: ▾/▸ for a folder, the status letter for a file.
pub fn glyph(r: &Row) -> &'static str {
    match r {
        Row::Dir { open: true, .. } => "▾",
        Row::Dir { .. } => "▸",
        Row::File { change, .. } => change.entry.kind.mark(),
    }
}

/// Row's `text`.
pub fn name<'r>(r: &'r Row) -> &'r str {
    let (Row::Dir { name, .. } | Row::File { name, .. }) = r;
    name
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::RefCell;

    // The same capture as the JSX example's test: a staged rename, a staged binary, a path with a space and a
    // non-ASCII untracked file.
    const STATUS: &str = "A  bin.dat\0RM new.txt\0old.txt\0 M sp ace.txt\0?? unt é.txt\0";
    const UNSTAGED: &str = "1\t0\tnew.txt\x001\t0\tsp ace.txt\0";
    const STAGED: &str = "-\t-\tbin.dat\x001\t0\t\0old.txt\0new.txt\0";

    fn e(path: &str, from: Option<&str>, kind: Kind) -> Entry {
        Entry {
            path: path.into(),
            from: from.map(Into::into),
            kind,
        }
    }

    fn ok(stdout: &str) -> Outcome<ExecResult> {
        Outcome::Ok(ExecResult {
            stdout: stdout.into(),
            ..Default::default()
        })
    }

    #[test]
    fn status_splits_staged_and_unstaged_and_keeps_a_renames_source() {
        let (staged, unstaged) = parse_status(STATUS);
        assert_eq!(
            staged,
            vec![
                e("bin.dat", None, Kind::Added),
                e("new.txt", Some("old.txt"), Kind::Renamed)
            ]
        );
        assert_eq!(
            unstaged,
            vec![
                e("new.txt", None, Kind::Modified),
                e("sp ace.txt", None, Kind::Modified),
                e("unt é.txt", None, Kind::Untracked)
            ]
        );
    }

    #[test]
    fn a_conflict_is_listed_once_and_ignored_files_are_skipped() {
        assert_eq!(
            parse_status("UU a.ts\0!! dist/x\0"),
            (vec![], vec![e("a.ts", None, Kind::Conflict)])
        );
        assert_eq!(parse_status(""), (vec![], vec![]));
        // Not git's shape: skipped, never a panic on a non-ASCII byte boundary.
        assert_eq!(parse_status("é\0éé\0"), (vec![], vec![]));
    }

    #[test]
    fn numstat_counts_keys_a_rename_by_its_new_path_and_marks_a_binary() {
        let s = parse_numstat(STAGED);
        assert_eq!(s.len(), 2);
        assert_eq!(
            s["bin.dat"],
            Counts {
                added: None,
                deleted: None
            }
        );
        assert_eq!(
            s["new.txt"],
            Counts {
                added: Some(1),
                deleted: Some(0)
            }
        );
        assert_eq!(
            parse_numstat(UNSTAGED)["sp ace.txt"],
            Counts {
                added: Some(1),
                deleted: Some(0)
            }
        );
    }

    #[test]
    fn each_side_gets_its_own_counts_as_spans() {
        let c = combine(
            parse_status(STATUS),
            &parse_numstat(UNSTAGED),
            &parse_numstat(STAGED),
        );
        let s = |v: &[FileChange]| v.iter().map(trailing).collect::<Vec<_>>();
        let one = |t: &str, tone: &'static str| vec![(t.to_owned(), tone)];
        assert_eq!(s(&c.staged), [one("bin", "d"), one("+1", "ok")]);
        assert_eq!(
            s(&c.unstaged),
            [one("+1", "ok"), one("+1", "ok"), one("new", "d")]
        );
    }

    #[test]
    fn spans_add_in_ok_delete_in_er_with_a_leading_space_and_none_for_nothing() {
        let f = |added, deleted| FileChange {
            entry: e("a", None, Kind::Modified),
            counts: Some(Counts { added, deleted }),
        };
        assert_eq!(
            trailing(&f(Some(8), Some(3))),
            [("+8".to_owned(), "ok"), (" -3".to_owned(), "er")]
        );
        assert_eq!(trailing(&f(Some(0), Some(40))), [(" -40".to_owned(), "er")]);
        assert!(trailing(&f(Some(0), Some(0))).is_empty());
        assert_eq!(head_text("main", 5), "main · 5 files ");
        assert_eq!(head_text("a1b2c3d", 1), "a1b2c3d · 1 file ");
    }

    #[test]
    fn opens_with_the_shells_open_file_or_says_why_not() {
        let seen = RefCell::new(Vec::new());
        let file = |path: &str, kind| FileChange {
            entry: e(path, None, kind),
            counts: None,
        };
        let run = |name: &str, args: &[&str]| {
            seen.borrow_mut().push(format!("{name} {}", args.join(" ")));
            Outcome::Ok(Value::Null)
        };
        assert_eq!(
            open(
                "/p/shop/",
                "/p/shop/",
                &file("src/a.ts", Kind::Modified),
                run
            ),
            None
        );
        assert_eq!(
            seen.borrow().as_slice(),
            ["open-file /p/shop/src/a.ts /p/shop/"]
        );
        // An agent in repo/sub: the path from the root, the folder as cwd.
        assert_eq!(
            open("/repo/sub", "/repo", &file("src/a.ts", Kind::Modified), run),
            None
        );
        assert_eq!(seen.borrow()[1], "open-file /repo/src/a.ts /repo/sub");
        assert_eq!(
            open("/p", "/p", &file("gone.ts", Kind::Deleted), run).as_deref(),
            Some("gone.ts is deleted: nothing to open")
        );
        assert_eq!(seen.borrow().len(), 2, "a deleted file runs nothing");
        let refused = |_: &str, _: &[&str]| Outcome::Refused {
            why: "Nothing opens files.".into(),
            fix: "Install the Files extension.".into(),
        };
        assert_eq!(
            open("/p", "/p", &file("a.ts", Kind::Modified), refused).as_deref(),
            Some("Nothing opens files. Install the Files extension.")
        );
    }

    #[test]
    fn loads_with_three_git_reads() {
        let calls = RefCell::new(Vec::new());
        let c = load(|args| {
            calls.borrow_mut().push(args.join(" "));
            match args[1..3] {
                ["status", _] => ok(STATUS),
                [_, "--numstat"] => ok(UNSTAGED),
                ["symbolic-ref", _] => ok("main\n"),
                _ => ok(STAGED),
            }
        })
        .unwrap();
        assert_eq!(c.unstaged.len(), 3);
        assert_eq!(c.branch, "main");
        assert_eq!(
            calls.into_inner(),
            [
                "--no-optional-locks status --porcelain=v1 -z",
                "--no-optional-locks diff --numstat -z",
                "--no-optional-locks diff --cached --numstat -z",
                "--no-optional-locks symbolic-ref --short -q HEAD"
            ]
        );
    }

    #[test]
    fn reads_the_root_or_none() {
        let seen = RefCell::new(String::new());
        let r = root(|a| {
            *seen.borrow_mut() = a.join(" ");
            ok("/repo\n")
        });
        assert_eq!(r.as_deref(), Some("/repo"));
        assert_eq!(
            seen.into_inner(),
            "--no-optional-locks rev-parse --show-toplevel"
        );
        assert_eq!(root(|_| Outcome::Error("gone".into())), None);
    }

    #[test]
    fn names_a_detached_head_by_its_short_sha() {
        let c = load(|args| match args[1] {
            "symbolic-ref" => Outcome::Ok(ExecResult {
                code: 1,
                ..Default::default()
            }),
            "rev-parse" => ok("a1b2c3d\n"),
            _ => ok(""),
        })
        .unwrap();
        assert_eq!(c.branch, "a1b2c3d");
    }

    #[test]
    fn says_a_folder_is_not_a_repository_with_the_fix() {
        let r = load(|_| {
            Outcome::Ok(ExecResult {
                code: 128,
                stderr: "fatal: not a git repository (or any of the parent directories): .git"
                    .into(),
                ..Default::default()
            })
        });
        assert_eq!(
            r,
            Err(Problem {
                why: "This folder is not a git repository.".into(),
                fix: "Open an agent in a git repository, or run `git init` here.".into()
            })
        );
    }

    #[test]
    fn shows_the_nodes_refusal_as_it_is() {
        let r = load(|_| Outcome::Refused {
            why: "may not run git".into(),
            fix: "add \"git\" to [requires] spawn".into(),
        });
        assert_eq!(
            r,
            Err(Problem {
                why: "may not run git".into(),
                fix: "add \"git\" to [requires] spawn".into()
            })
        );
    }

    #[test]
    fn stages_with_a_double_dash_so_a_path_like_dash_x_is_not_a_flag() {
        let seen = RefCell::new(String::new());
        assert_eq!(
            stage(
                |a| {
                    *seen.borrow_mut() = a.join(" ");
                    ok("")
                },
                "-x.ts"
            ),
            Ok(())
        );
        assert_eq!(seen.into_inner(), "add -- -x.ts");
    }

    /// git names an untracked folder `dir/`: one row with that name, not a folder with a nameless file.
    #[test]
    fn an_untracked_folder_is_one_row_in_the_tree() {
        let f = |path: &str| FileChange {
            entry: e(path, None, Kind::Untracked),
            counts: None,
        };
        let files = [f("src/a.ts"), f(".orrery/"), f("src/new/")];
        let names: Vec<String> = rows(&files, true, &HashSet::new())
            .iter()
            .map(|r| name(r).to_owned())
            .collect();
        assert_eq!(names, [".orrery/", "src/", "a.ts", "new/"]);
    }

    #[test]
    fn rows_flat_and_as_a_tree_with_folded_folders() {
        let f = |path: &str, from: Option<&str>| FileChange {
            entry: e(path, from, Kind::Modified),
            counts: None,
        };
        let files = [
            f("src/ui/b.ts", None),
            f("README.md", None),
            f("src/a.ts", None),
            f("src/ui/c.ts", Some("src/ui/old.ts")),
        ];
        let lines = |folded: &[&str], tree: bool| {
            let folded = folded.iter().map(|s| s.to_string()).collect();
            rows(&files, tree, &folded)
                .iter()
                // What Row draws: `indent` spaces, the glyph, a space, the text.
                .map(|r| format!("{}{} {}", " ".repeat(indent(r)), glyph(r), name(r)))
                .collect::<Vec<_>>()
        };
        assert_eq!(
            lines(&[], false),
            [
                " M src/ui/b.ts",
                " M README.md",
                " M src/a.ts",
                " M src/ui/old.ts → src/ui/c.ts"
            ]
        );
        assert_eq!(
            lines(&[], true),
            [
                " M README.md",
                " ▾ src/",
                "   M a.ts",
                "   ▾ ui/",
                "     M b.ts",
                "     M old.ts → c.ts"
            ]
        );
        assert_eq!(
            lines(&["src/ui/"], true),
            [" M README.md", " ▾ src/", "   M a.ts", "   ▸ ui/"]
        );
        assert_eq!(lines(&["src/"], true), [" M README.md", " ▸ src/"]);
        assert!(rows(&[], true, &HashSet::new()).is_empty());
    }
}

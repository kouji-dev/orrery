//! Create pull request, from the Changes dialog: what it reads (gh signed in, the branch, origin's default branch and
//! the others, pushed or not, a pull request open for it already), the title and body drafted from the commits, the
//! push asked first, and `gh pr create`. The port of `../changes/views/pr.ts`; its `prForm` is [`PrForm`].

use crate::changes::{Problem, QUIET, failure, number_after, push, stdout_of};
use crate::controller::Host;
use orrery_view::{ExecResult, Outcome, Value};

#[derive(Clone, Debug, PartialEq)]
pub struct Commit {
    pub subject: String,
    pub body: String,
}

/// A pull request on GitHub: its number and its page.
#[derive(Clone, Debug, PartialEq)]
pub struct Opened {
    pub number: u64,
    pub url: String,
}

#[derive(Clone, Debug, PartialEq)]
pub struct PrInfo {
    pub branch: String,
    /// The base proposed: origin's default branch.
    pub base: String,
    /// origin's branches, the head left out.
    pub bases: Vec<String>,
    /// The branch tracks a remote branch.
    pub upstream: bool,
    /// Commits not pushed yet (0 without an upstream).
    pub unpushed: u64,
    /// A pull request open for this branch already.
    pub existing: Option<Opened>,
}

const INSTALL: &str =
    "Install the GitHub CLI from https://cli.github.com, then run `gh auth login` in a terminal and try again.";

/// gh's failure in words, with what to do.
pub fn gh_problem(r: &Outcome<ExecResult>) -> Problem {
    match r {
        Outcome::Refused { why, fix } => Problem::new(why, fix),
        Outcome::Error(e) => {
            let lower = e.to_lowercase();
            if ["not found", "no such file", "cannot find", "not recognized", "enoent"]
                .iter()
                .any(|w| lower.contains(w))
            {
                Problem::new("The GitHub CLI (gh) is not installed on this machine.", INSTALL)
            } else {
                Problem::new(e, "Check that the machine is connected, then try again.")
            }
        }
        Outcome::Ok(r) => {
            let stderr = r.stderr.trim();
            let lower = stderr.to_lowercase();
            let has = |words: &[&str]| words.iter().any(|w| lower.contains(w));
            if has(&["gh auth login", "not logged in", "authentication"]) {
                Problem::new("gh is not signed in to GitHub.", "Run `gh auth login` in a terminal, then try again.")
            } else if has(&["no git remotes", "could not determine", "none of the git remotes"]) {
                Problem::new(
                    "This folder has no GitHub repository gh can find.",
                    "Add a GitHub remote (git remote add origin <url>), then try again.",
                )
            } else if stderr.is_empty() {
                Problem::new(format!("gh exited with code {}.", r.code), "Fix what gh says, then try again.")
            } else {
                Problem::new(stderr, "Fix what gh says, then try again.")
            }
        }
    }
}

fn git(h: &impl Host, cwd: &str, args: &[&str]) -> Outcome<ExecResult> {
    let mut all = vec![QUIET];
    all.extend(args);
    h.exec("git", &all, cwd)
}

fn ran(r: &Outcome<ExecResult>) -> bool {
    matches!(r, Outcome::Ok(x) if x.code == 0)
}

fn lines(s: &str) -> Vec<&str> {
    s.split('\n').map(str::trim).filter(|l| !l.is_empty()).collect()
}

/// The pull request's number from its page (`…/pull/42`), 0 when there is none.
pub fn number_of(url: &str) -> u64 {
    number_after(url, "/pull/").unwrap_or(0)
}

/// What Create pull request needs, or why it cannot. shortcut: the remote is `origin`; a fork's `upstream` is not
/// offered.
pub fn prepare_pr(h: &impl Host, cwd: &str) -> Result<PrInfo, Problem> {
    let auth = h.exec("gh", &["auth", "status"], cwd);
    if !ran(&auth) {
        return Err(gh_problem(&auth));
    }
    let head = git(h, cwd, &["rev-parse", "--abbrev-ref", "HEAD"]);
    if let Some(p) = failure(&head) {
        return Err(p);
    }
    let branch = head.ok().map(|r| r.stdout.trim().to_owned()).unwrap_or_default();
    if branch == "HEAD" {
        return Err(Problem::new(
            "No branch is checked out (a detached HEAD).",
            "Make a branch from the branch chip, then try again.",
        ));
    }
    let upstream = ran(&git(h, cwd, &["rev-parse", "--abbrev-ref", "--symbolic-full-name", "@{u}"]));
    let unpushed = if upstream {
        stdout_of(git(h, cwd, &["rev-list", "--count", "@{u}..HEAD"]))
            .and_then(|s| s.trim().parse().ok())
            .unwrap_or(0)
    } else {
        0
    };
    let def = stdout_of(git(h, cwd, &["symbolic-ref", "--short", "refs/remotes/origin/HEAD"]));
    let remote = stdout_of(git(h, cwd, &["branch", "-r", "--format=%(refname:short)"])).unwrap_or_default();
    let bases: Vec<String> = lines(&remote)
        .into_iter()
        .filter(|b| b.starts_with("origin/") && *b != "origin/HEAD")
        .map(|b| b["origin/".len()..].to_owned())
        .filter(|b| *b != branch)
        .collect();
    let from_def = def
        .map(|d| {
            let d = d.trim();
            d.strip_prefix("origin/").unwrap_or(d).to_owned()
        })
        .unwrap_or_default();
    let has = |b: &str| bases.iter().any(|x| x == b);
    let base = if !from_def.is_empty() {
        from_def
    } else if has("main") {
        "main".into()
    } else if has("master") {
        "master".into()
    } else {
        bases.first().cloned().unwrap_or_else(|| "main".into())
    };
    let bases = if has(&base) {
        bases
    } else {
        std::iter::once(base.clone()).chain(bases).collect()
    };
    let mut info = PrInfo {
        branch,
        base,
        bases,
        upstream,
        unpushed,
        existing: None,
    };
    // gh finds a branch's pull request only once the branch is on GitHub.
    if upstream {
        let v = h.exec("gh", &["pr", "view", &info.branch, "--json", "number,url,state"], cwd);
        // Not JSON: treated as none; Create says gh's words if it refuses.
        if let Some(o) = stdout_of(v).and_then(|s| s.parse::<Value>().ok()) {
            let state = o.get("state").map(|s| s.as_str().map_or_else(|| s.to_string(), str::to_owned));
            let url = o.get("url").and_then(Value::as_str).unwrap_or_default();
            if state.is_some_and(|s| s.to_uppercase() == "OPEN") && !url.is_empty() {
                info.existing = Some(Opened {
                    number: o.get("number").and_then(Value::as_u64).unwrap_or(0),
                    url: url.to_owned(),
                });
            }
        }
    }
    Ok(info)
}

/// `git log --format=%s%x1f%b%x1e`: a subject and a body per commit, newest first.
pub fn parse_log(out: &str) -> Vec<Commit> {
    out.split('\x1e')
        .map(str::trim)
        .filter(|c| !c.is_empty())
        .map(|c| {
            let mut f = c.split('\x1f');
            Commit {
                subject: f.next().unwrap_or_default().trim().to_owned(),
                body: f.next().unwrap_or_default().trim().to_owned(),
            }
        })
        .collect()
}

/// The commits on the branch that `origin/<base>` does not have, newest first.
pub fn commits_ahead(h: &impl Host, cwd: &str, base: &str) -> Result<Vec<Commit>, Problem> {
    let r = git(h, cwd, &["log", "--format=%s%x1f%b%x1e", &format!("origin/{base}..HEAD")]);
    match failure(&r) {
        Some(p) => Err(Problem::new(
            p.why.strip_prefix("fatal: ").unwrap_or(&p.why),
            format!("Fetch it (git fetch origin {base}), or pick another base."),
        )),
        None => Ok(parse_log(&r.ok().map(|r| r.stdout).unwrap_or_default())),
    }
}

/// A pull request's title and body.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Draft {
    pub title: String,
    pub body: String,
}

/// As `gh pr create --fill`: one commit gives its subject and body; more give the branch's name and their subjects,
/// oldest first.
pub fn draft_from(branch: &str, commits: &[Commit]) -> Draft {
    if let [one] = commits {
        return Draft {
            title: one.subject.clone(),
            body: one.body.clone(),
        };
    }
    let last = branch.rsplit('/').next().unwrap_or(branch);
    // `-` and `_` runs as one space.
    let mut name = String::new();
    let mut sep = false;
    for ch in last.chars() {
        let dash = ch == '-' || ch == '_';
        if !dash {
            name.push(ch);
        } else if !sep {
            name.push(' ');
        }
        sep = dash;
    }
    let name = name.trim();
    let mut chars = name.chars();
    let title = match chars.next() {
        Some(c) => c.to_uppercase().chain(chars).collect(),
        None => String::new(),
    };
    let body = commits
        .iter()
        .rev()
        .map(|c| format!("- {}", c.subject))
        .collect::<Vec<_>>()
        .join("\n");
    Draft { title, body }
}

pub fn nothing_ahead(branch: &str, base: &str) -> Problem {
    Problem::new(
        format!("{branch} has no commits that {base} does not have."),
        "Commit on the branch first, or pick another base.",
    )
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct NewPr {
    pub branch: String,
    pub base: String,
    pub title: String,
    pub body: String,
    pub draft: bool,
    pub ahead: usize,
}

/// `gh pr create`, the head named so gh never asks where to push; answers the new pull request.
pub fn create_pr(h: &impl Host, cwd: &str, pr: &NewPr) -> Result<Opened, Problem> {
    let title = pr.title.trim();
    if title.is_empty() {
        return Err(Problem::new("A pull request needs a title.", "Type one, then create it."));
    }
    if pr.base.is_empty() {
        return Err(Problem::new("No base branch is picked.", "Pick the branch to merge into."));
    }
    if pr.ahead == 0 {
        return Err(nothing_ahead(&pr.branch, &pr.base));
    }
    let mut args = vec![
        "pr", "create", "--head", &pr.branch, "--base", &pr.base, "--title", title, "--body", &pr.body,
    ];
    if pr.draft {
        args.push("--draft");
    }
    let r = h.exec("gh", &args, cwd);
    if let Outcome::Ok(x) = &r
        && x.code == 0
    {
        let url = lines(&x.stdout).pop().unwrap_or_default().to_owned();
        return Ok(Opened {
            number: number_of(&url),
            url,
        });
    }
    Err(gh_problem(&r))
}

/// `gh pr view <n> --web`: the pull request's page in the browser of the session's machine.
pub fn open_on_github(h: &impl Host, cwd: &str, n: u64) -> Result<(), Problem> {
    let r = h.exec("gh", &["pr", "view", &n.to_string(), "--web"], cwd);
    if ran(&r) { Ok(()) } else { Err(gh_problem(&r)) }
}

/// The dialog's state: read, drafted, asked to push, created. Every call is the person's own press. The TS `busy`
/// is left out: a view's calls block, so nothing draws while one runs.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct PrForm {
    pub open: bool,
    pub info: Option<PrInfo>,
    /// Why it cannot go on (gh, sign-in, branch, base); the form stays for what can be fixed in it.
    pub problem: Option<Problem>,
    /// `None` while the commits are read.
    pub ahead: Option<Vec<Commit>>,
    pub title: String,
    pub body: String,
    pub base: String,
    pub draft: bool,
    /// Push is asked first: the branch is not on GitHub, or has commits it does not have.
    pub asking: bool,
    /// The pull request just created.
    pub created: Option<Opened>,
    drafted: Draft,
}

impl PrForm {
    fn read_ahead(&mut self, h: &impl Host, cwd: &str, base: &str) {
        self.ahead = None;
        let commits = match commits_ahead(h, cwd, base) {
            Err(p) => {
                self.ahead = Some(vec![]);
                self.problem = Some(p);
                return;
            }
            Ok(c) => c,
        };
        let branch = self.info.as_ref().map(|i| i.branch.clone());
        self.problem = commits.is_empty().then(|| nothing_ahead(branch.as_deref().unwrap_or("The branch"), base));
        // Re-draft only what the person has not edited.
        let next = draft_from(branch.as_deref().unwrap_or_default(), &commits);
        if self.title == self.drafted.title {
            self.title = next.title.clone();
        }
        if self.body == self.drafted.body {
            self.body = next.body.clone();
        }
        self.drafted = next;
        self.ahead = Some(commits);
    }

    /// Open the dialog and read what it needs; a branch with a pull request shows that one instead.
    pub fn start(&mut self, h: &impl Host, cwd: Option<&str>) {
        let Some(c) = cwd else { return };
        *self = PrForm {
            open: true,
            ..PrForm::default()
        };
        match prepare_pr(h, c) {
            Err(p) => self.problem = Some(p),
            Ok(i) => {
                self.base = i.base.clone();
                let existing = i.existing.is_some();
                let base = i.base.clone();
                self.info = Some(i);
                if !existing {
                    self.read_ahead(h, c, &base);
                }
            }
        }
    }

    pub fn close(&mut self) {
        self.open = false;
        self.asking = false;
    }

    pub fn pick(&mut self, h: &impl Host, cwd: Option<&str>, b: &str) {
        let Some(c) = cwd else { return };
        if b == self.base {
            return;
        }
        self.base = b.to_owned();
        self.read_ahead(h, c, b);
    }

    /// Push (tracked from now on when it was not), then Create goes on.
    pub fn push(&mut self, h: &impl Host, cwd: Option<&str>) {
        self.asking = false;
        let (Some(c), Some(i)) = (cwd, self.info.clone()) else {
            return;
        };
        if let Err(p) = push(h, c, &i.branch, !i.upstream, false) {
            self.problem = Some(p);
            return;
        }
        self.info = Some(PrInfo {
            upstream: true,
            unpushed: 0,
            ..i.clone()
        });
        h.notify(&format!("Pushed {}.", i.branch));
        self.create(h, cwd);
    }

    pub fn create(&mut self, h: &impl Host, cwd: Option<&str>) {
        let (Some(c), Some(i)) = (cwd, &self.info) else {
            return;
        };
        // Not on GitHub, or behind the local branch: ask to push first; Push goes on to Create.
        if !i.upstream || i.unpushed > 0 {
            self.asking = true;
            return;
        }
        let pr = NewPr {
            branch: i.branch.clone(),
            base: self.base.clone(),
            title: self.title.clone(),
            body: self.body.clone(),
            draft: self.draft,
            ahead: self.ahead.as_ref().map_or(0, Vec::len),
        };
        match create_pr(h, c, &pr) {
            Err(p) => self.problem = Some(p),
            Ok(o) => {
                h.notify(&format!("Pull request #{} created.", o.number));
                self.created = Some(o);
            }
        }
    }

    /// Create can run: read, no pull request yet, commits ahead, a title.
    pub fn ready(&self) -> bool {
        self.info.as_ref().is_some_and(|i| i.existing.is_none())
            && self.ahead.as_ref().is_some_and(|a| !a.is_empty())
            && !self.title.trim().is_empty()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::controller::double::{Answer, Double, exit, fail, ok};

    fn g(args: &str) -> String {
        format!("exec git --no-optional-locks {args}")
    }
    const LOG_OUT: &str = "Second\x1f\x1e\nFirst line\x1fWhy it matters\n\x1e\n";

    /// Signed in, on `fix/login-page`, not pushed, two commits ahead of main.
    fn ready() -> Vec<(String, Answer)> {
        vec![
            ("exec gh auth status".into(), exit("", 0, "Logged in to github.com")),
            (g("rev-parse --abbrev-ref HEAD"), ok("fix/login-page\n")),
            (
                g("rev-parse --abbrev-ref --symbolic-full-name @{u}"),
                exit("", 128, "fatal: no upstream configured for branch 'fix/login-page'"),
            ),
            (g("symbolic-ref --short refs/remotes/origin/HEAD"), ok("origin/main\n")),
            (g("branch -r --format=%(refname:short)"), ok("origin/HEAD\norigin/main\norigin/develop\n")),
            (g("log --format=%s%x1f%b%x1e origin/main..HEAD"), ok(LOG_OUT)),
        ]
    }

    /// Pushed and tracked, in step with GitHub.
    fn pushed() -> Vec<(String, Answer)> {
        vec![
            (g("rev-parse --abbrev-ref --symbolic-full-name @{u}"), ok("origin/fix/login-page\n")),
            (g("rev-list --count @{u}..HEAD"), ok("0\n")),
            (
                "exec gh pr view fix/login-page --json number,url,state".into(),
                exit("", 1, "no pull requests found for branch \"fix/login-page\""),
            ),
        ]
    }

    const CREATE: &str = "exec gh pr create --head fix/login-page --base main --title Login page --body - First line\n- Second";

    fn double(sets: &[Vec<(String, Answer)>]) -> Double {
        let app = Double::default();
        for set in sets {
            for (k, v) in set {
                app.set(k, v.clone());
            }
        }
        app
    }

    #[test]
    fn drafts_the_title_and_body_from_the_commits_as_gh_fill_does() {
        let commits = parse_log(LOG_OUT);
        assert_eq!(
            draft_from("fix/login-page", &commits),
            Draft { title: "Login page".into(), body: "- First line\n- Second".into() }
        );
        let one = [Commit { subject: "One".into(), body: "Body".into() }];
        assert_eq!(draft_from("x", &one), Draft { title: "One".into(), body: "Body".into() });
        assert_eq!(number_of("https://github.com/o/r/pull/42"), 42);
    }

    #[test]
    fn opens_prefilled_origins_default_as_the_base_the_other_branches_to_pick_the_commits_draft() {
        let app = double(&[ready()]);
        let mut f = PrForm::default();
        f.start(&app, Some("/p"));
        assert_eq!(
            f.info,
            Some(PrInfo {
                branch: "fix/login-page".into(),
                base: "main".into(),
                bases: vec!["main".into(), "develop".into()],
                upstream: false,
                unpushed: 0,
                existing: None
            })
        );
        assert_eq!(
            (f.base.as_str(), f.title.as_str(), f.body.as_str(), f.draft),
            ("main", "Login page", "- First line\n- Second", false)
        );
        assert_eq!(f.ahead.as_ref().map(Vec::len), Some(2));
        assert!(f.ready());
    }

    #[test]
    fn says_how_to_get_gh_when_it_is_missing_and_how_to_sign_in_when_signed_out() {
        let app = double(&[ready()]);
        app.set("exec gh auth status", fail("`gh` was not found on this machine's PATH"));
        let mut f = PrForm::default();
        f.start(&app, Some("/p"));
        let p = f.problem.clone().unwrap();
        assert_eq!(p.why, "The GitHub CLI (gh) is not installed on this machine.");
        assert!(p.fix.contains("cli.github.com"));
        assert!(!f.ready());
        app.set(
            "exec gh auth status",
            exit("", 1, "You are not logged into any GitHub hosts. To log in, run: gh auth login"),
        );
        f.start(&app, Some("/p"));
        let p = f.problem.clone().unwrap();
        assert_eq!(p.why, "gh is not signed in to GitHub.");
        assert!(p.fix.contains("gh auth login"));
    }

    #[test]
    fn a_branch_not_on_github_asks_to_push_first_push_pushes_with_set_upstream_then_creates() {
        let app = double(&[ready()]);
        app.set(&g("rev-parse --show-toplevel"), ok("/p\n"));
        app.set(&g("remote"), ok("origin\n"));
        app.set("exec git push --set-upstream origin fix/login-page", ok(""));
        app.set(CREATE, ok("https://github.com/o/r/pull/7\n"));
        let mut f = PrForm::default();
        f.start(&app, Some("/p"));
        f.create(&app, Some("/p"));
        assert!(f.asking);
        assert!(!app.calls().iter().any(|c| c.f == "exec" && c.args.get(2).map(String::as_str) == Some("create")));
        f.push(&app, Some("/p"));
        assert_eq!(f.created, Some(Opened { number: 7, url: "https://github.com/o/r/pull/7".into() }));
    }

    #[test]
    fn a_branch_with_an_open_pull_request_shows_that_one_instead_of_the_form() {
        let app = double(&[ready(), pushed()]);
        app.set(
            "exec gh pr view fix/login-page --json number,url,state",
            ok(r#"{"number":12,"url":"https://github.com/o/r/pull/12","state":"OPEN"}"#),
        );
        let mut f = PrForm::default();
        f.start(&app, Some("/p"));
        assert_eq!(
            f.info.as_ref().and_then(|i| i.existing.clone()),
            Some(Opened { number: 12, url: "https://github.com/o/r/pull/12".into() })
        );
        assert!(!f.ready());
        // A merged one is history: the form opens.
        app.set(
            "exec gh pr view fix/login-page --json number,url,state",
            ok(r#"{"number":3,"url":"https://github.com/o/r/pull/3","state":"MERGED"}"#),
        );
        assert_eq!(prepare_pr(&app, "/p").unwrap().existing, None);
    }

    #[test]
    fn creates_on_a_pushed_branch_draft_when_asked_and_answers_its_number_and_link() {
        let app = double(&[ready(), pushed()]);
        app.set(
            &format!("{CREATE} --draft"),
            ok("Creating pull request…\nhttps://github.com/o/r/pull/8\n"),
        );
        let mut f = PrForm::default();
        f.start(&app, Some("/p"));
        f.draft = true;
        f.create(&app, Some("/p"));
        assert!(!f.asking);
        assert_eq!(f.created, Some(Opened { number: 8, url: "https://github.com/o/r/pull/8".into() }));
    }

    #[test]
    fn refuses_with_nothing_ahead_no_title_or_no_base_before_gh_runs() {
        let app = Double::default();
        let pr = NewPr {
            branch: "fix/x".into(),
            base: "main".into(),
            title: "T".into(),
            ..NewPr::default()
        };
        assert_eq!(create_pr(&app, "/p", &pr).unwrap_err().why, "fix/x has no commits that main does not have.");
        let no_title = NewPr { ahead: 1, title: " ".into(), ..pr.clone() };
        assert_eq!(create_pr(&app, "/p", &no_title).unwrap_err().why, "A pull request needs a title.");
        let no_base = NewPr { ahead: 1, base: String::new(), ..pr };
        assert_eq!(create_pr(&app, "/p", &no_base).unwrap_err().why, "No base branch is picked.");
        assert!(app.calls().is_empty());
    }
}

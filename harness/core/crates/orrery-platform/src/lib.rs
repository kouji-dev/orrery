//! What differs per operating system: one trait per concern, one implementation
//! per OS. Nothing else in the harness asks which OS it is on (`cargo xtask
//! platform-check` refuses a `cfg` outside this crate and tests).
//!
//! ```no_run
//! use orrery_platform::{Os, Paths};
//! let home = Os::home();
//! ```
//!
//! [`Os`] is chosen at compile time, so a call costs what a plain function does.
//! A method with no macOS answer does not compile, rather than quietly doing nothing.
//!
//! The traits of logic and text ([`Target`], [`Paths`], [`Env`], [`Shell`],
//! [`Service`], [`Desktop`]) are implemented for [`windows::Windows`],
//! [`macos::MacOs`] and [`linux::Linux`] on every machine, so each OS's rules
//! are tested anywhere. The traits that call the system ([`Processes`], [`Files`],
//! [`Stats`], [`Channels`], [`Terminal`]) exist only for the OS being built.
//!
//! # Limits
//!
//! - Published to crates.io with the SDK, since `orrery-ext-api`, `orrery-config`
//!   and `orrery-policy` depend on it. Not an API for extension authors.
//! - Not shared with the desktop app, which keeps its own layer: a fix here is not a fix there.
//! - Any Unix that is not macOS gets the Linux implementation, unsupported.
//! - [`Paths::CASE_INSENSITIVE`] is a fixed answer per OS. A case-sensitive macOS
//!   volume is still folded, so a rule for `/A` also matches `/a` there.
//! - macOS does not enforce a memory ceiling ([`Processes::ENFORCES_MEMORY`]).

use std::io;
use std::path::{Path, PathBuf};
use std::process::Command;

pub mod linux;
pub mod macos;
#[cfg(feature = "signals")]
pub mod signals;
#[cfg(unix)]
mod unix;
pub mod windows;

/// This machine's implementation of every trait.
#[cfg(windows)]
pub type Os = windows::Windows;
/// This machine's implementation of every trait.
#[cfg(target_os = "macos")]
pub type Os = macos::MacOs;
/// This machine's implementation of every trait.
#[cfg(all(unix, not(target_os = "macos")))]
pub type Os = linux::Linux;

#[cfg(unix)]
pub use unix::{Hold, StdinReplies, StdoutBytes, Tree};
#[cfg(windows)]
pub use windows::{Hold, StdinReplies, StdoutBytes, Tree};

/// Why [`StdinReplies::wait`] came back.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum Woke {
    /// This many bytes were read.
    Bytes(usize),
    /// The terminal may have another size now.
    Resized,
    /// Nothing came in time.
    Quiet,
    /// Nothing will come any more: the terminal is gone, or stdin never was one.
    End,
}

/// Takes variables out of this process, so nothing it starts has them. A name no variable can have is passed over. Call it
/// while the process has one thread: on Unix another one may be reading the environment.
#[allow(unsafe_code, reason = "there is no safe remove_var")]
pub fn forget_vars<'a>(names: impl IntoIterator<Item = &'a str>) {
    for name in names {
        if !name.is_empty() && !name.contains(['=', '\0']) {
            // SAFETY: the caller has not started a second thread.
            unsafe { std::env::remove_var(name) }
        }
    }
}

/// Names this OS and its release builds.
pub trait Target {
    /// `windows`, `macos` or `linux`, as `std::env::consts::OS` says them.
    const NAME: &'static str;
    /// Whether a cloud instance or a container node may run on it.
    const IS_LINUX: bool = false;
    /// The release triple for a CPU, as `install.sh` spells it.
    fn triple(arch: &str) -> String;
    /// This machine's release triple.
    #[must_use]
    fn this_triple() -> String {
        Self::triple(std::env::consts::ARCH)
    }
}

/// Where things are, and how a path is written.
pub trait Paths {
    /// Where the filesystem folds case, so a rule must fold it too.
    const CASE_INSENSITIVE: bool;
    /// Where `\\server\share`, `\\.\pipe\x` and `\\?\UNC\…` name another machine
    /// or a device rather than a local file. Elsewhere `//x` is a local path.
    const NETWORK_PATHS: bool = false;
    /// The home folder. `HOME` wins everywhere, so a test or a dev home can move it.
    #[must_use]
    fn home() -> Option<PathBuf> {
        std::env::var_os("HOME")
            .filter(|h| !h.is_empty())
            .map(PathBuf::from)
    }
    /// Where an administrator's `managed.toml` lives.
    fn managed_config() -> PathBuf;
    /// A path with no verbatim prefix: the form a rule compiles to.
    fn plain(path: &Path) -> PathBuf {
        path.to_path_buf()
    }
    /// A path as git writes it in `safe.directory`.
    fn for_git(text: String) -> String {
        text
    }
    /// A path that may be opened whatever its length.
    fn long(path: &Path) -> PathBuf {
        path.to_path_buf()
    }
    /// A tool's file name: `pnpm`, or `pnpm.cmd` where it is a shim.
    fn script(stem: &str) -> String {
        stem.to_owned()
    }
}

/// The mark around the `PATH` a login shell is asked to print: its profile may print anything before and after.
pub const PATH_MARK: &str = "__ORRERY_PATH__";

/// What stands between the two [`PATH_MARK`]s of a login shell's output, when it is a `PATH` at all.
#[must_use]
pub fn marked_path(out: &str) -> Option<&str> {
    let (_, rest) = out.split_once(PATH_MARK)?;
    let (path, _) = rest.split_once(PATH_MARK)?;
    (!path.trim().is_empty()).then_some(path)
}

/// What a child process inherits.
pub trait Env {
    /// What an extension's process may inherit from the host (decision 0066 §5).
    /// The OS needs these to run anything; nothing else crosses.
    const GUEST_VARS: &'static [&'static str];
    /// A variable that stops a bare program name resolving to a file in the
    /// current folder before `PATH` (a repo's own `node.exe` starting in
    /// Node's place), where the OS looks there first.
    const NO_CURRENT_DIR_LOOKUP: Option<(&'static str, &'static str)> = None;
}

/// How a command line is run.
pub trait Shell {
    /// The shell, and the flag that makes it take one command line.
    const LINE: (&'static str, &'static str);
    /// What the `bash` tool's command is: shown to the model.
    const LINE_DESCRIPTION: &'static str;
    /// The shell line that prints the working folder.
    const PRINT_CWD: &'static str = "pwd";
    /// Whether a `\` in a line escapes the next character, rather than separate folders.
    const BACKSLASH_ESCAPES: bool = true;
    /// Hand a shell line (flags, then the line) to the command.
    fn line_args(cmd: &mut Command, args: &[String]) {
        cmd.args(args);
    }
    /// What a model must know to write a command here.
    fn tool_note() -> String;
    /// Whether `path` is a script only the shell can start: an npm shim.
    fn needs_shell(path: &Path) -> bool {
        let _ = path;
        false
    }
    /// Extensions to try for a bare program name, best first.
    fn exe_extensions() -> Vec<String> {
        vec![String::new()]
    }
    /// The file to start in a terminal for `command`, a name or a path: a name is found in `path`, then in this process's
    /// own `PATH`; `None` when it is in neither. As written where the terminal looks it up itself.
    fn program_in(command: &str, path: &std::ffi::OsStr) -> Option<PathBuf> {
        let _ = path;
        Some(PathBuf::from(command))
    }
    /// One argument, quoted for this platform's shell line ([`Shell::LINE`]).
    fn quote_arg(arg: &str) -> String {
        if !arg.is_empty()
            && arg
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || "-_./:=@%+,".contains(c))
        {
            return arg.to_owned();
        }
        format!("'{}'", arg.replace('\'', "'\\''"))
    }
    /// The `(program, args)` that runs shell `line` in a new terminal window
    /// the person can type into, which stays open: a sign-in. Hand the args
    /// over with [`Shell::line_args`].
    fn in_new_window(line: &str) -> (String, Vec<String>) {
        (
            "x-terminal-emulator".to_owned(),
            vec![
                "-e".to_owned(),
                "/bin/sh".to_owned(),
                "-c".to_owned(),
                format!("{line}; exec /bin/sh"),
            ],
        )
    }
    /// The `(program, leading args)` that can actually start `path`.
    /// `powershell` names PowerShell, asked for only when one is needed.
    fn launch_prefix(path: &Path, powershell: &dyn Fn() -> String) -> (String, Vec<String>) {
        let _ = powershell;
        (path.display().to_string(), Vec::new())
    }
}

/// How a spawned tree is isolated from this process.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum Lead {
    /// It leads a process group, in this session (and this terminal).
    Group,
    /// It leads a session of its own, with no controlling terminal.
    Session,
}

/// How a contained child meets a console. Only Windows tells them apart.
#[derive(Copy, Clone, Debug, Default, PartialEq, Eq)]
pub enum Console {
    /// A console of its own, never shown: the console programs it starts reuse it
    /// instead of opening a window each. Costs a console host process.
    #[default]
    Hidden,
    /// No console at all. Only for a child whose stdio is all piped and which
    /// starts its own children with [`Processes::no_console`]: a console program
    /// it starts any other way opens a visible window.
    Detached,
    /// This process's console: a terminal client draws in it.
    Shared,
}

/// What containment is asked to do.
#[derive(Copy, Clone, Debug, Default)]
pub struct Limits {
    /// The per-process memory ceiling, when one was granted.
    pub memory_bytes: Option<u64>,
    /// A child started with breakaway may leave the job (Windows). Only a node
    /// that restarts itself needs it: its successor must outlive it.
    pub allow_breakaway: bool,
    /// Its console (Windows).
    pub console: Console,
}

/// Where a process comes from and when it started, read in one go: a parent and a start of two different processes never
/// mix, whatever ends in between.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub struct Born {
    /// Its parent's id.
    pub parent: u32,
    /// The system's own value (Windows: a `FILETIME`; Linux: clock ticks since the boot; macOS: microseconds). Only
    /// compared with another one of this machine.
    pub started: u64,
}

/// Spawning, containing and ending processes.
pub trait Processes {
    /// Whether the kernel enforces a memory ceiling here.
    const ENFORCES_MEMORY: bool;
    /// Whether a detached start needs a hop through the shell (Windows, whose
    /// child inherits the handles of a pipe a script reads to its end).
    const DETACH_NEEDS_HOP: bool = false;
    /// Whether a process whose parent ended is given another one (Unix), so that a parent's id is always the parent's.
    /// Windows keeps the id of the one that ended, which another process may have by now.
    const ORPHANS_ARE_ADOPTED: bool = false;
    /// The `PATH` a terminal the person opens has, when a started app does not get it: one opened from the Finder
    /// or a desktop launcher has the system's bare `PATH`, without Homebrew, nvm or `~/.local/bin`, so `claude`
    /// is "not found" in it and in everything it starts. `None` where an app already has the person's `PATH`
    /// (Windows), or when the login shell did not answer within 5 s: the caller keeps the `PATH` it has.
    #[must_use]
    fn login_path() -> Option<std::ffi::OsString> {
        None
    }
    /// Never open a console window for this child.
    fn no_console(cmd: &mut Command) {
        let _ = cmd;
    }
    /// Share this process's console with the child: a TUI with no console never
    /// draws. Undoes [`Self::no_console`].
    fn share_console(cmd: &mut Command) {
        let _ = cmd;
    }
    /// Set the command up before it is spawned. On Windows it sets the creation
    /// flags whole (the console comes from `limits`) and starts the child
    /// suspended: [`Hold::attach`] must follow the spawn, or the child never runs.
    fn isolate(cmd: &mut Command, lead: Lead, limits: Limits);
    /// What must exist before the spawn for the tree to be held after it.
    ///
    /// # Errors
    ///
    /// The OS will not create it.
    fn hold(limits: Limits) -> io::Result<Hold>;
    /// Hold this process's own descendants until it ends, however it ends.
    ///
    /// # Errors
    ///
    /// An outer job forbids it. The caller carries on without it.
    fn contain_self() -> io::Result<()> {
        Ok(())
    }
    /// Start it so it outlives this process and this terminal.
    fn detach(cmd: &mut Command, breakaway: bool);
    /// Where process `pid` comes from; `None` when it runs no more (a zombie included).
    ///
    /// # Errors
    ///
    /// The system does not say: another account's process.
    fn born(pid: u32) -> io::Result<Option<Born>>;
    /// What tells process `pid` from every other that has or had its id on this machine, whatever its clock did since:
    /// kept in a file, and compared for equality only. `None` when it runs no more.
    ///
    /// # Errors
    ///
    /// As [`Self::born`].
    fn birth_mark(pid: u32) -> io::Result<Option<String>> {
        Ok(Self::born(pid)?.map(|b| b.started.to_string()))
    }
    /// End one process, and only the one that started at `started` ([`Born::started`]): an id used again is left alone.
    /// Asked first (`SIGTERM`); `now` does not ask (`SIGKILL`). Windows never asks. Already gone is `Ok`.
    ///
    /// # Errors
    ///
    /// `PermissionDenied`: the system does not let this user end it.
    fn end_process(pid: u32, started: u64, now: bool) -> io::Result<()>;
    /// The processes with a window a person can see. A console's window is not its program's. Empty where the system
    /// does not say (Linux, macOS).
    ///
    /// # Errors
    ///
    /// The windows cannot be listed.
    fn windows() -> io::Result<Vec<u32>> {
        Ok(Vec::new())
    }
    /// Ask the windows of that one process to close, as their close button does. Nothing where [`Self::windows`] is empty.
    ///
    /// # Errors
    ///
    /// `PermissionDenied`: the program has more rights than this one.
    fn ask_close(pid: u32, started: u64) -> io::Result<()> {
        let _ = (pid, started);
        Ok(())
    }
    /// Whether this process runs as root.
    fn is_root() -> bool {
        false
    }
    /// Give a folder to the session user of a container (uid 1000).
    fn chown_session(path: &Path) {
        let _ = path;
    }
}

/// Files and their rights.
pub trait Files {
    /// Whether a running process holds its working directory, so that removing
    /// it fails until the process lets go.
    const DIRS_STAY_HELD: bool = false;
    /// Whether `path` is on a share or on a drive that stands for one, told without asking the share: it may be away.
    /// Only Windows can say.
    fn on_a_share(path: &Path) -> bool {
        let _ = path;
        false
    }
    /// Owner-only: the mode where the system has modes, a one-entry access list on Windows.
    ///
    /// # Errors
    ///
    /// The file cannot be changed.
    fn restrict(path: &Path) -> io::Result<()>;
    /// Create a file only its owner can read.
    ///
    /// # Errors
    ///
    /// It exists, or cannot be written.
    fn create_private(path: &Path, text: &str) -> io::Result<()>;
    /// Create a folder only its owner can enter, and the ones above it that are missing. One that is there stays as it is.
    /// On Windows it takes the rights of the folder it is in: the person's profile lets nobody else in.
    ///
    /// # Errors
    ///
    /// It cannot be made.
    fn create_private_dir(path: &Path) -> io::Result<()> {
        std::fs::create_dir_all(path)
    }
    /// Mark it executable, where the system has such a mark.
    ///
    /// # Errors
    ///
    /// The file cannot be changed.
    fn set_executable(path: &Path) -> io::Result<()>;
    /// Whether it carries an executable mark. `false` where there is none.
    fn is_executable(path: &Path) -> bool;
    /// A symlink to a directory.
    ///
    /// # Errors
    ///
    /// The OS refused (on Windows it needs Developer Mode or a privilege).
    fn symlink_dir(target: &Path, link: &Path) -> io::Result<()>;
    /// Remove a symlink to a directory.
    ///
    /// # Errors
    ///
    /// It cannot be removed.
    fn remove_symlink(path: &Path) -> io::Result<()>;
    /// A link to a directory, or where links need rights, a file naming it.
    ///
    /// # Errors
    ///
    /// It cannot be written.
    fn link_or_note(target: &Path, link: &Path) -> io::Result<()>;
    /// Refuse a link or a FIFO when this is opened, and never block on one.
    fn no_follow(options: &mut std::fs::OpenOptions) {
        let _ = options;
    }
    /// Whether two metadata are of one file, where the system can say.
    fn same_file(a: &std::fs::Metadata, b: &std::fs::Metadata) -> bool {
        let _ = (a, b);
        true
    }
}

/// Starting a program at login.
pub trait Service {
    /// Whether registration is a scheduled task rather than a file.
    const USES_TASK_SCHEDULER: bool = false;
    /// Where the definition goes. `None` where the system keeps none in a file.
    fn file(home: &Path, xdg_config: Option<&Path>, name: &str) -> Option<PathBuf>;
    /// The definition's text. `path` is the search path the program runs with.
    fn definition(exe: &Path, args: &[String], path: Option<&str>) -> String;
    /// The commands that register it, in order: `(tool, args, must succeed)`.
    fn register(file: &Path, name: &str) -> Vec<(String, Vec<String>, bool)>;
    /// The commands that unregister it, in order: `(tool, args, must succeed)`.
    fn unregister(file: &Path, name: &str) -> Vec<(String, Vec<String>, bool)>;
    /// How a person calls what starts it.
    fn label(file: &Path) -> String;
}

/// What a person's desktop offers.
pub trait Desktop {
    /// What opens a link or a folder, given one argument.
    const OPENER: &'static str;
    /// A stable id for this machine. `None` when unreadable.
    fn machine_id() -> Option<String>;
    /// The program that shows the system's open dialog and prints the path picked, and what to say when it is not
    /// installed. `folders`: a folder is picked, else a file. `None` where the dialog is an API, not a program
    /// (Windows: the caller shows it). A cancelled dialog exits with a failure and prints nothing ([`Self::PICK_CANCELLED`]
    /// names what it writes to stderr then, where it writes anything).
    #[must_use]
    fn pick_command(
        folders: bool,
        title: &str,
        start: Option<&Path>,
    ) -> Option<(String, Vec<String>)> {
        let _ = (folders, title, start);
        None
    }
    /// What [`Self::pick_command`]'s program writes to stderr when the person cancelled; empty: it writes nothing.
    const PICK_CANCELLED: &'static str = "";
    /// What to do when [`Self::pick_command`]'s program is not on this computer.
    const PICK_MISSING: &'static str = "type the path";
}

/// A process's memory.
pub trait Stats {
    /// What it holds that no other process shares. `None` when the OS will not
    /// say, and the caller's resident set stands in.
    fn private_bytes(pid: u32) -> Option<u64>;
}

/// A private local channel: a named pipe on Windows, a Unix socket in a private
/// folder elsewhere. The folder goes when the value does.
#[derive(Debug)]
pub struct PrivateChannel {
    /// What goes in [`Channels::name`], and after `pipe:` in an endpoint.
    pub name: String,
    dir: Option<PathBuf>,
}

impl Drop for PrivateChannel {
    fn drop(&mut self) {
        if let Some(dir) = &self.dir {
            let _ = std::fs::remove_dir_all(dir);
        }
    }
}

/// Listening and dialling a local channel.
pub trait Channels {
    /// A new channel's name, and its folder. `unique` keeps two apart; `file`
    /// names the socket inside its folder.
    ///
    /// # Errors
    ///
    /// The folder cannot be made, or no temporary folder gives a path short
    /// enough for a socket: the message says what to set.
    fn private(unique: &str, file: &str) -> io::Result<PrivateChannel>;
    /// The name interprocess takes, to listen on or to dial.
    ///
    /// # Errors
    ///
    /// The name is not valid here.
    fn name(name: &str) -> io::Result<interprocess::local_socket::Name<'_>>;
    /// The name of a channel that outlives one spawn (a node, `serve`), reachable only
    /// by this user. On Unix a socket in `/tmp/orrery-<uid>/`, a folder only they can
    /// enter; on Windows a named pipe. `listening` makes the folder and clears a socket
    /// a crash left, if nothing answers on it.
    ///
    /// # Errors
    ///
    /// The folder belongs to someone else or others can enter it: dialling it would
    /// hand them what the client sends. The message says what to do.
    fn shared_name(
        name: &str,
        listening: bool,
    ) -> io::Result<interprocess::local_socket::Name<'static>>;
}

/// Why a folder cannot hold a private socket. `None` when it can. Text only, so the
/// rule is tested on every OS.
#[cfg(any(unix, test))]
#[must_use]
fn folder_problem(dir: &Path, is_real_dir: bool, owner: u32, me: u32, mode: u32) -> Option<String> {
    let why = if !is_real_dir {
        "is not a folder"
    } else if owner != me {
        "belongs to another user"
    } else if mode & 0o077 != 0 {
        "can be entered by other users"
    } else {
        return None;
    };
    Some(format!(
        "{} {why}, so a socket there would not be private: remove it, then run this again",
        dir.display()
    ))
}

/// The terminal.
pub trait Terminal {
    /// Colour is 24-bit here unless something says otherwise.
    const TRUECOLOR_DEFAULT: bool;
    /// Whether a client given the terminal must stay in this process's group.
    /// Unix: only the foreground group may touch a terminal, and the kernel
    /// stops any other with SIGTTOU or SIGTTIN.
    const CLIENT_SHARES_GROUP: bool;
    /// Whether stderr, a terminal, reads escape sequences. Turns them on where
    /// they are off by default.
    fn stderr_takes_escapes() -> bool {
        true
    }
}

/// `<dir>/<unique>/<file>` is short enough to be a socket, from the first of
/// `dirs` that gives one. Text only, so each OS's limit is tested anywhere.
#[cfg(any(unix, test))]
#[must_use]
fn socket_dir(dirs: &[PathBuf], unique: &str, file: &str, max: usize) -> Option<PathBuf> {
    dirs.iter()
        .map(|d| d.join(unique))
        .find(|d| d.join(file).as_os_str().len() < max)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_system_names_its_own_open_dialog() {
        let start = Path::new("/home/me/api");
        let (program, args) = macos::MacOs::pick_command(true, "Folder", Some(start)).unwrap();
        assert_eq!(program, "osascript");
        // The title and the folder are arguments of the script, never pasted into it.
        assert_eq!(&args[args.len() - 2..], ["Folder", "/home/me/api"]);
        assert!(args[1].contains("choose folder") && !args[1].contains("Folder\""));
        assert!(
            macos::MacOs::pick_command(false, "File", None).unwrap().1[1].contains("choose file")
        );
        let (program, args) = linux::Linux::pick_command(true, "Folder", Some(start)).unwrap();
        assert_eq!(program, "zenity");
        assert_eq!(
            args,
            [
                "--file-selection",
                "--title",
                "Folder",
                "--directory",
                "--filename",
                "/home/me/api/"
            ]
        );
        assert_eq!(
            linux::Linux::pick_command(false, "File", None).unwrap().1,
            ["--file-selection", "--title", "File"]
        );
        // Windows' dialog is an API: its caller shows it.
        assert!(windows::Windows::pick_command(true, "Folder", None).is_none());
    }

    #[test]
    fn a_login_shells_path_is_what_stands_between_the_marks() {
        let out = format!("Welcome!\n{PATH_MARK}/opt/homebrew/bin:/usr/bin{PATH_MARK}\nbye");
        assert_eq!(marked_path(&out), Some("/opt/homebrew/bin:/usr/bin"));
        // A profile that failed before the line ran, or an empty PATH: nothing to take.
        assert_eq!(marked_path("zsh: command not found: brew"), None);
        assert_eq!(marked_path(&format!("{PATH_MARK}{PATH_MARK}")), None);
    }

    #[test]
    fn only_windows_scripts_need_the_shell() {
        use crate::linux::Linux;
        use crate::macos::MacOs;
        use crate::windows::Windows;
        assert!(Windows::needs_shell(Path::new("C:/npm/claude.cmd")));
        assert!(Windows::needs_shell(Path::new("C:/npm/claude.BAT")));
        assert!(!Windows::needs_shell(Path::new("C:/bin/claude.exe")));
        assert!(!Linux::needs_shell(Path::new("/usr/bin/claude.cmd")));
        assert!(!MacOs::needs_shell(Path::new("/usr/bin/claude.cmd")));
        assert_eq!(Windows::PRINT_CWD, "cd");
        assert_eq!(Linux::PRINT_CWD, "pwd");
    }

    #[test]
    fn a_sign_in_line_is_quoted_and_opened_in_a_window_of_its_own() {
        use crate::linux::Linux;
        use crate::macos::MacOs;
        use crate::windows::Windows;
        assert_eq!(Linux::quote_arg("--login"), "--login");
        assert_eq!(Linux::quote_arg("it's"), r"'it'\''s'");
        assert_eq!(Windows::quote_arg("a b"), "^\"a b^\"");
        assert_eq!(Windows::quote_arg("x&y"), "^\"x^&y^\"");
        let (program, args) = Windows::in_new_window("claude /login");
        assert_eq!(program, "cmd");
        assert_eq!(
            args.last().map(String::as_str),
            Some("start \"\" cmd /K claude /login")
        );
        let (program, args) = MacOs::in_new_window("gemini \"auth\"");
        assert_eq!(program, "osascript");
        assert!(
            args[1].contains(r#"do script "gemini \"auth\"""#),
            "{args:?}"
        );
        assert_eq!(
            Linux::in_new_window("pi login").1[3],
            "pi login; exec /bin/sh"
        );
    }

    #[test]
    fn only_a_folder_that_is_yours_alone_holds_a_socket() {
        let dir = Path::new("/tmp/orrery-501");
        assert_eq!(folder_problem(dir, true, 501, 501, 0o700), None);
        let squatted = folder_problem(dir, true, 0, 501, 0o700).unwrap();
        assert!(squatted.contains("another user") && squatted.contains("remove it"));
        assert!(
            folder_problem(dir, true, 501, 501, 0o755)
                .unwrap()
                .contains("other users")
        );
        assert!(
            folder_problem(dir, false, 501, 501, 0o700)
                .unwrap()
                .contains("not a folder")
        );
    }

    #[test]
    fn a_long_temp_folder_falls_back_to_a_short_one_and_none_is_refused() {
        let long = PathBuf::from(format!("/var/{}", "x".repeat(90)));
        let dirs = [long.clone(), PathBuf::from("/tmp")];
        let picked = socket_dir(&dirs, "orrery-ext-1-abcdef", "e.sock", 104).unwrap();
        assert!(picked.starts_with("/tmp"));
        assert!(socket_dir(&[long], "orrery-ext-1-abcdef", "e.sock", 104).is_none());
    }
}

/// `Ok` when the other end of a dialled local socket is this user's process (audit S12): every client
/// calls it right after connecting, before a byte is sent. On Windows a pipe's name can be taken first by
/// another account, so the server's token user is compared with ours; a Unix socket's folder rights
/// already decide who can listen there.
///
/// # Errors
///
/// Another account's program serves the name, or its user cannot be read (fails closed); the message
/// says the fix.
pub fn served_by_this_user(
    stream: &impl interprocess::local_socket::traits::StreamCommon,
) -> std::io::Result<()> {
    #[cfg(windows)]
    {
        let pid = stream.peer_creds()?.pid().ok_or_else(|| {
            std::io::Error::new(
                std::io::ErrorKind::PermissionDenied,
                "the pipe's server process is unknown",
            )
        })?;
        windows::pipe_server_is_mine(pid)
    }
    #[cfg(not(windows))]
    {
        let _ = stream;
        Ok(())
    }
}

/// `options` for a listener only this user may connect to: on Windows the pipe gets an owner-only access list
/// (the default lets every local account read it); a Unix socket's rights are its folder's, set where it is made.
///
/// # Errors
///
/// The user's identity cannot be read (Windows).
pub fn owner_only_listener(
    options: interprocess::local_socket::ListenerOptions<'_>,
) -> std::io::Result<interprocess::local_socket::ListenerOptions<'_>> {
    #[cfg(windows)]
    {
        use interprocess::os::windows::local_socket::ListenerOptionsExt as _;
        Ok(options.security_descriptor(windows::owner_only_pipe()?))
    }
    #[cfg(not(windows))]
    Ok(options)
}

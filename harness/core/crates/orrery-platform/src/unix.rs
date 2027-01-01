//! What macOS and Linux share. System calls only: their own files hold their text.

use std::io;
use std::os::unix::fs::{MetadataExt as _, OpenOptionsExt as _, PermissionsExt as _};
use std::os::unix::process::CommandExt as _;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::atomic::{AtomicI32, Ordering};
use std::time::Duration;

use crate::{Lead, Limits, PrivateChannel, Woke};

/// Nothing to prepare on Unix: the group exists once the child does.
#[derive(Debug)]
pub struct Hold;

impl Hold {
    /// Take hold of the child that was just started.
    ///
    /// # Errors
    ///
    /// Never on Unix.
    pub fn attach(self, pid: Option<u32>) -> io::Result<Tree> {
        Ok(Tree {
            group: AtomicI32::new(pid.and_then(|p| i32::try_from(p).ok()).unwrap_or(0)),
        })
    }
}

/// The grip on one spawned tree: its process group. Dropping it kills the tree,
/// since Unix has no handle that does: that is what makes a cancelled call take
/// its grandchildren with it instead of leaving them under `init`.
#[derive(Debug)]
pub struct Tree {
    /// The group id; 0 once there is none to signal.
    group: AtomicI32,
}

impl Tree {
    /// Kill the child and everything it spawned, now.
    pub fn kill(&self) {
        signal(self.group.load(Ordering::Acquire));
    }

    /// The leader was reaped: kill what is left of its group now and never
    /// signal that id again, since an emptied group's id may be reused.
    pub fn reaped(&self) {
        signal(self.group.swap(0, Ordering::AcqRel));
    }
}

fn signal(group: i32) {
    if group > 0 {
        // SAFETY: `killpg` has no memory-safety contract. A group already gone
        // answers ESRCH, the outcome wanted anyway.
        unsafe {
            libc::killpg(group, libc::SIGKILL);
        }
    }
}

impl Drop for Tree {
    fn drop(&mut self) {
        self.kill();
    }
}

pub(crate) fn isolate(cmd: &mut Command, lead: Lead, limits: Limits) {
    let memory = limits.memory_bytes;
    match lead {
        Lead::Group if memory.is_none() => {
            cmd.process_group(0);
        }
        _ => {
            let session = lead == Lead::Session;
            // SAFETY: the closure runs between `fork` and `exec` in the child,
            // where only async-signal-safe calls are allowed. `setsid`, `setpgid`
            // and `setrlimit` are all on that list, and nothing here allocates.
            unsafe {
                cmd.pre_exec(move || {
                    if session {
                        libc::setsid();
                    } else {
                        libc::setpgid(0, 0);
                    }
                    if let Some(bytes) = memory {
                        let limit = libc::rlimit {
                            rlim_cur: bytes as libc::rlim_t,
                            rlim_max: bytes as libc::rlim_t,
                        };
                        libc::setrlimit(libc::RLIMIT_AS, &limit);
                    }
                    Ok(())
                });
            }
        }
    }
}

/// See [`crate::Processes::end_process`].
/// shortcut: Unix ends by id, so one used again between the look and the signal would get it; `pidfd_send_signal`
/// (Linux 5.3) closes that when it matters.
pub(crate) fn end_process<P: crate::Processes>(
    pid: u32,
    started: u64,
    now: bool,
) -> io::Result<()> {
    if P::born(pid)?.is_none_or(|b| b.started != started) {
        return Ok(());
    }
    // 0, 1 and what is negative as a pid name a group, init or everything.
    let Some(id) = i32::try_from(pid).ok().filter(|p| *p > 1) else {
        return Err(io::ErrorKind::PermissionDenied.into());
    };
    let signal = if now { libc::SIGKILL } else { libc::SIGTERM };
    // SAFETY: `kill` has no memory-safety contract, and `id` names one process.
    if unsafe { libc::kill(id, signal) } == 0 {
        return Ok(());
    }
    let e = io::Error::last_os_error();
    if e.raw_os_error() == Some(libc::ESRCH) {
        Ok(())
    } else {
        Err(e)
    }
}

pub(crate) fn detach(cmd: &mut Command) {
    // Its own process group: a terminal's hangup is not its.
    cmd.process_group(0);
}

pub(crate) fn restrict(path: &Path) -> io::Result<()> {
    std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o600))
}

pub(crate) fn create_private(path: &Path, text: &str) -> io::Result<()> {
    use std::io::Write as _;
    let mut file = std::fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .mode(0o600)
        .open(path)?;
    file.write_all(text.as_bytes())
}

pub(crate) fn create_private_dir(path: &Path) -> io::Result<()> {
    use std::os::unix::fs::DirBuilderExt as _;
    let mut dir = std::fs::DirBuilder::new();
    dir.recursive(true).mode(0o700).create(path)
}

pub(crate) fn set_executable(path: &Path) -> io::Result<()> {
    std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o755))
}

pub(crate) fn is_executable(path: &Path) -> bool {
    std::fs::metadata(path).is_ok_and(|m| m.permissions().mode() & 0o111 != 0)
}

pub(crate) fn no_follow(options: &mut std::fs::OpenOptions) {
    options.custom_flags(libc::O_NOFOLLOW | libc::O_NONBLOCK);
}

pub(crate) fn same_file(a: &std::fs::Metadata, b: &std::fs::Metadata) -> bool {
    a.dev() == b.dev() && a.ino() == b.ino()
}

/// A socket in a folder only this user can enter, under `$TMPDIR`, or `/tmp`
/// when `$TMPDIR` would make the path too long for a socket.
pub(crate) fn private_channel(unique: &str, file: &str, max: usize) -> io::Result<PrivateChannel> {
    use std::os::unix::fs::DirBuilderExt as _;
    let dirs = [std::env::temp_dir(), PathBuf::from("/tmp")];
    let dir = crate::socket_dir(&dirs, unique, file, max).ok_or_else(|| {
        io::Error::other(format!(
            "no temporary folder gives a socket path under {max} bytes: set TMPDIR to a shorter folder, such as /tmp"
        ))
    })?;
    std::fs::DirBuilder::new().mode(0o700).create(&dir)?;
    Ok(PrivateChannel {
        name: dir.join(file).to_string_lossy().into_owned(),
        dir: Some(dir),
    })
}

pub(crate) fn channel_name(name: &str) -> io::Result<interprocess::local_socket::Name<'_>> {
    use interprocess::local_socket::{GenericFilePath, ToFsName as _};
    name.to_fs_name::<GenericFilePath>()
}

/// See [`crate::Channels::shared_name`]. Fixed under `/tmp` rather than `$TMPDIR`: a
/// launchd agent, a systemd unit and a shell must all find the same socket.
pub(crate) fn shared_name(
    name: &str,
    listening: bool,
) -> io::Result<interprocess::local_socket::Name<'static>> {
    use interprocess::local_socket::{GenericFilePath, ToFsName as _};
    use std::os::unix::fs::DirBuilderExt as _;
    // SAFETY: `geteuid` takes nothing and cannot fail.
    let me = unsafe { libc::geteuid() };
    let dir = PathBuf::from(format!("/tmp/orrery-{me}"));
    if listening {
        match std::fs::DirBuilder::new().mode(0o700).create(&dir) {
            Err(e) if e.kind() != io::ErrorKind::AlreadyExists => return Err(e),
            _ => {}
        }
    }
    // Not following a link: `/tmp` is anyone's, so the name may be a trap.
    match std::fs::symlink_metadata(&dir) {
        Ok(m) => {
            if let Some(why) = crate::folder_problem(&dir, m.is_dir(), m.uid(), me, m.mode()) {
                return Err(io::Error::other(why));
            }
        }
        // Nothing listens yet: the dial below says so as any missing socket does.
        Err(e) if e.kind() == io::ErrorKind::NotFound => {}
        Err(e) => return Err(e),
    }
    let path = dir.join(name);
    if listening
        && std::os::unix::net::UnixStream::connect(&path)
            .is_err_and(|e| e.kind() == io::ErrorKind::ConnectionRefused)
    {
        let _ = std::fs::remove_file(&path);
    }
    path.to_fs_name::<GenericFilePath>()
}

/// Reads the terminal's replies from stdin with a deadline. Create it after raw
/// mode is on and drop it before the key reader starts.
#[derive(Debug, Default)]
pub struct StdinReplies;

impl StdinReplies {
    /// Ready to read.
    #[must_use]
    pub fn new() -> Self {
        Self
    }

    /// `Ok(0)` when nothing arrived in time.
    ///
    /// # Errors
    ///
    /// Reading stdin failed.
    pub fn read_timeout(&mut self, buf: &mut [u8], timeout: Duration) -> io::Result<usize> {
        let mut fd = libc::pollfd {
            fd: 0,
            events: libc::POLLIN,
            revents: 0,
        };
        let ms = i32::try_from(timeout.as_millis()).unwrap_or(i32::MAX);
        // SAFETY: `fd` is a valid pollfd and the count is 1.
        let ready = unsafe { libc::poll(&mut fd, 1, ms) };
        if ready < 0 {
            let e = io::Error::last_os_error();
            return if e.kind() == io::ErrorKind::Interrupted {
                Ok(0)
            } else {
                Err(e)
            };
        }
        if ready == 0 || fd.revents & libc::POLLIN == 0 {
            return Ok(0);
        }
        // SAFETY: `buf` is valid for `buf.len()` bytes.
        let n = unsafe { libc::read(0, buf.as_mut_ptr().cast(), buf.len()) };
        if n < 0 {
            Err(io::Error::last_os_error())
        } else {
            Ok(n as usize)
        }
    }

    /// Wait for bytes or a new window size, `limit` at most, for ever without one.
    ///
    /// # Errors
    ///
    /// Reading stdin failed.
    pub fn wait(&mut self, buf: &mut [u8], limit: Option<Duration>) -> io::Result<Woke> {
        let resized = resizes()?;
        let end = limit.map(|l| std::time::Instant::now() + l);
        loop {
            let ms = match end {
                None => -1,
                Some(end) => {
                    let left = end.saturating_duration_since(std::time::Instant::now());
                    if left.is_zero() {
                        return Ok(Woke::Quiet);
                    }
                    i32::try_from(left.as_millis()).unwrap_or(i32::MAX).max(1)
                }
            };
            let mut fds = [0, resized].map(|fd| libc::pollfd {
                fd,
                events: libc::POLLIN,
                revents: 0,
            });
            // SAFETY: `fds` holds two valid pollfds.
            if unsafe { libc::poll(fds.as_mut_ptr(), 2, ms) } < 0 {
                let e = io::Error::last_os_error();
                if e.kind() == io::ErrorKind::Interrupted {
                    continue;
                }
                return Err(e);
            }
            if fds[1].revents & libc::POLLIN != 0 {
                let mut marks = [0u8; 64];
                // SAFETY: `marks` is valid for its length; the pipe does not block.
                unsafe { libc::read(resized, marks.as_mut_ptr().cast(), marks.len()) };
                return Ok(Woke::Resized);
            }
            // A hangup or an error is read too: the read says which.
            if fds[0].revents != 0 {
                // SAFETY: `buf` is valid for `buf.len()` bytes.
                let n = unsafe { libc::read(0, buf.as_mut_ptr().cast(), buf.len()) };
                return match usize::try_from(n) {
                    Ok(0) => Ok(Woke::End),
                    Ok(n) => Ok(Woke::Bytes(n)),
                    Err(_) => match io::Error::last_os_error() {
                        e if e.kind() == io::ErrorKind::Interrupted => continue,
                        // What a terminal that hung up answers.
                        e if e.raw_os_error() == Some(libc::EIO) => Ok(Woke::End),
                        e => Err(e),
                    },
                };
            }
        }
    }
}

/// Where the handler of `SIGWINCH` writes.
static RESIZED: AtomicI32 = AtomicI32::new(-1);

extern "C" fn on_resize(_: libc::c_int) {
    let mark = 1u8;
    // SAFETY: `write` may be called in a signal handler; a full pipe already says it.
    unsafe {
        libc::write(
            RESIZED.load(Ordering::Relaxed),
            std::ptr::from_ref(&mark).cast(),
            1,
        );
    }
}

/// The end of a pipe that reads a byte when the window's size changes, made once: a signal may come to any thread, so
/// it cannot wake the one that waits by itself.
fn resizes() -> io::Result<i32> {
    static PIPE: std::sync::OnceLock<Result<i32, i32>> = std::sync::OnceLock::new();
    let made = PIPE.get_or_init(|| {
        let last = || io::Error::last_os_error().raw_os_error().unwrap_or(0);
        let mut ends = [0i32; 2];
        // SAFETY: `ends` holds the two descriptors `pipe` writes; the calls after it act on those, and the handler
        // given does only what a handler may.
        unsafe {
            if libc::pipe(ends.as_mut_ptr()) != 0 {
                return Err(last());
            }
            for fd in ends {
                libc::fcntl(fd, libc::F_SETFL, libc::O_NONBLOCK);
                libc::fcntl(fd, libc::F_SETFD, libc::FD_CLOEXEC);
            }
            RESIZED.store(ends[1], Ordering::Relaxed);
            let mut action: libc::sigaction = std::mem::zeroed();
            action.sa_sigaction = on_resize as extern "C" fn(libc::c_int) as libc::sighandler_t;
            action.sa_flags = libc::SA_RESTART;
            libc::sigemptyset(&mut action.sa_mask);
            if libc::sigaction(libc::SIGWINCH, &action, std::ptr::null_mut()) != 0 {
                return Err(last());
            }
        }
        Ok(ends[0])
    });
    made.map_err(io::Error::from_raw_os_error)
}

/// Stdout for another terminal's bytes, as they are.
#[derive(Debug, Default)]
pub struct StdoutBytes;

impl StdoutBytes {
    /// Ready to write.
    #[must_use]
    pub fn new() -> Self {
        Self
    }

    /// Write `bytes` and flush them.
    ///
    /// # Errors
    ///
    /// Stdout does not take them: the terminal is gone.
    pub fn write(&mut self, bytes: &[u8]) -> io::Result<()> {
        use std::io::Write as _;
        let mut out = io::stdout().lock();
        out.write_all(bytes)?;
        out.flush()
    }
}

/// The person's shell (`SHELL`, else zsh, else sh) run as a terminal runs it, login and interactive, to print its
/// `PATH` between two marks. Five seconds at most: a profile that waits for a key must not hold the app's start.
pub fn login_path() -> Option<std::ffi::OsString> {
    use std::io::Read as _;

    let shell = std::env::var_os("SHELL")
        .map(PathBuf::from)
        .filter(|s| s.is_file())
        .or_else(|| {
            ["/bin/zsh", "/bin/sh"]
                .into_iter()
                .map(PathBuf::from)
                .find(|s| s.is_file())
        })?;
    let mark = crate::PATH_MARK;
    // fish keeps PATH as a list; the others as one string.
    let line = if shell.file_name().is_some_and(|n| n == "fish") {
        format!("printf '%s%s%s' {mark} (string join : $PATH) {mark}")
    } else {
        format!("printf '%s%s%s' {mark} \"$PATH\" {mark}")
    };
    let mut child = Command::new(&shell)
        .args(["-l", "-i", "-c", &line])
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::null())
        .spawn()
        .ok()?;
    let mut stdout = child.stdout.take()?;
    let reader = std::thread::spawn(move || {
        let mut out = String::new();
        let _ = stdout.read_to_string(&mut out);
        out
    });
    let deadline = std::time::Instant::now() + Duration::from_secs(5);
    loop {
        match child.try_wait() {
            Ok(Some(_)) => break,
            Ok(None) if std::time::Instant::now() < deadline => {
                std::thread::sleep(Duration::from_millis(20))
            }
            // Our own child, by its handle.
            _ => {
                let _ = child.kill();
                let _ = child.wait();
                return None;
            }
        }
    }
    let out = reader.join().ok()?;
    crate::marked_path(&out).map(std::ffi::OsString::from)
}

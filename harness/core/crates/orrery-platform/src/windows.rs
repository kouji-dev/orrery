//! Windows: Job Objects, `cmd.exe`, named pipes, the scheduled task.

use std::path::{Component, Path, PathBuf, Prefix};

use crate::{Desktop, Env, Paths, Service, Shell, Target};

/// Windows.
#[derive(Debug)]
pub struct Windows;

impl Target for Windows {
    const NAME: &'static str = "windows";
    fn triple(arch: &str) -> String {
        format!("{arch}-pc-windows-msvc")
    }
}

impl Paths for Windows {
    const CASE_INSENSITIVE: bool = true;
    const NETWORK_PATHS: bool = true;

    fn home() -> Option<PathBuf> {
        ["HOME", "USERPROFILE"]
            .iter()
            .find_map(|k| std::env::var_os(k).filter(|h| !h.is_empty()))
            .map(PathBuf::from)
    }

    fn managed_config() -> PathBuf {
        let base = std::env::var_os("ProgramData")
            .map_or_else(|| PathBuf::from(r"C:\ProgramData"), PathBuf::from);
        base.join("Orrery").join("managed.toml")
    }

    fn plain(path: &Path) -> PathBuf {
        let Some(Component::Prefix(prefix)) = path.components().next() else {
            return path.to_path_buf();
        };
        let text = path.as_os_str().to_string_lossy();
        match prefix.kind() {
            // `\\?\C:\a` -> `C:\a`
            Prefix::VerbatimDisk(_) => PathBuf::from(text[4..].to_owned()),
            // `\\?\UNC\server\share\a` -> `\server\share\a`: as the policy matcher
            // has always reduced it, one backslash short of the plain form.
            Prefix::VerbatimUNC(..) => PathBuf::from(format!(r"\{}", &text[8..])),
            // `\\?\` over something that is not a disk or a share has no plain
            // form to reduce to; leaving it alone keeps it comparable with itself.
            _ => path.to_path_buf(),
        }
    }

    fn for_git(text: String) -> String {
        text.trim_start_matches(r"\\?\").replace('\\', "/")
    }

    fn long(path: &Path) -> PathBuf {
        let raw = path.as_os_str().to_string_lossy().into_owned();
        if raw.starts_with(r"\\?\") || raw.starts_with(r"\\.\") {
            return path.to_path_buf();
        }
        if let Ok(absolute) = std::path::absolute(path) {
            let text = absolute.as_os_str().to_string_lossy().into_owned();
            if let Some(share) = text.strip_prefix(r"\\") {
                return PathBuf::from(format!(r"\\?\UNC\{share}"));
            }
            return PathBuf::from(format!(r"\\?\{text}"));
        }
        path.to_path_buf()
    }

    fn script(stem: &str) -> String {
        format!("{stem}.cmd")
    }
}

impl Env for Windows {
    const NO_CURRENT_DIR_LOOKUP: Option<(&'static str, &'static str)> =
        Some(("NoDefaultCurrentDirectoryInExePath", "1"));
    const GUEST_VARS: &'static [&'static str] = &[
        "PATH",
        "PATHEXT",
        "SystemRoot",
        "SystemDrive",
        "windir",
        "ComSpec",
        "TEMP",
        "TMP",
        "USERPROFILE",
        "HOMEDRIVE",
        "HOMEPATH",
        "APPDATA",
        "LOCALAPPDATA",
        "ProgramData",
        "ProgramFiles",
        "NUMBER_OF_PROCESSORS",
        "PROCESSOR_ARCHITECTURE",
        "OS",
    ];
}

impl Shell for Windows {
    const LINE: (&'static str, &'static str) = ("cmd", "/C");
    const LINE_DESCRIPTION: &'static str = "One cmd.exe command line, passed as written.";
    const PRINT_CWD: &'static str = "cd";
    const BACKSLASH_ESCAPES: bool = false;

    #[cfg(windows)]
    fn line_args(cmd: &mut std::process::Command, args: &[String]) {
        use std::os::windows::process::CommandExt as _;
        let Some((line, flags)) = args.split_last() else {
            return;
        };
        // `/S` first: cmd then strips the outer pair of quotes and nothing else,
        // whatever the line holds.
        cmd.raw_arg("/S");
        for flag in flags {
            cmd.raw_arg(flag);
        }
        cmd.raw_arg(format!("\"{line}\""));
    }

    fn tool_note() -> String {
        "This machine is Windows and the command runs in cmd.exe (`cmd /C`): use cmd \
         syntax (dir, type, findstr, where, set), not du, ls, grep or cat. A program in the \
         current folder needs its path: .\\build.bat, not build.bat. For PowerShell, \
         call it: powershell -NoProfile -Command \"<script>\"."
            .to_owned()
    }

    /// Quoted for the C runtime, then every character `cmd` would act on
    /// escaped.
    fn quote_arg(arg: &str) -> String {
        let mut quoted = String::from('"');
        let mut slashes = 0usize;
        for c in arg.chars() {
            if c == '\\' {
                slashes += 1;
                continue;
            }
            if c == '"' {
                quoted.push_str(&"\\".repeat(slashes * 2 + 1));
            } else {
                quoted.push_str(&"\\".repeat(slashes));
            }
            slashes = 0;
            quoted.push(c);
        }
        quoted.push_str(&"\\".repeat(slashes * 2));
        quoted.push('"');
        quoted
            .chars()
            .flat_map(|c| {
                if "()%!^\"<>&|".contains(c) {
                    vec!['^', c]
                } else {
                    vec![c]
                }
            })
            .collect()
    }

    /// `start` opens a console of its own; `cmd /K` keeps it open after.
    fn in_new_window(line: &str) -> (String, Vec<String>) {
        (
            "cmd".to_owned(),
            vec![
                "/D".to_owned(),
                "/C".to_owned(),
                format!("start \"\" cmd /K {line}"),
            ],
        )
    }

    fn needs_shell(path: &Path) -> bool {
        path.extension()
            .and_then(|e| e.to_str())
            .is_some_and(|e| e.eq_ignore_ascii_case("cmd") || e.eq_ignore_ascii_case("bat"))
    }

    /// What `CreateProcessW` can start first. An extensionless npm shim and a
    /// Git-Bash script share a name with the real thing, so `""` comes last.
    fn exe_extensions() -> Vec<String> {
        let preferred = [".exe", ".com", ".cmd", ".bat", ".ps1"];
        let mut exts: Vec<String> = preferred.iter().map(|s| (*s).to_owned()).collect();
        if let Some(pathext) = std::env::var_os("PATHEXT") {
            for raw in pathext.to_string_lossy().split(';') {
                let ext = raw.trim().to_ascii_lowercase();
                // `.js`, `.vbs` and `.wsf` are in a default PATHEXT and would
                // resolve to something Windows opens rather than something it runs.
                if ext.is_empty() || matches!(ext.as_str(), ".js" | ".vbs" | ".wsf" | ".msc") {
                    continue;
                }
                if !exts.iter().any(|e| e.eq_ignore_ascii_case(&ext)) {
                    exts.push(ext);
                }
            }
        }
        exts.push(String::new());
        exts
    }

    /// Its extension is completed for a path too (`bin\agent` is `agent.cmd`), so [`Shell::needs_shell`] can tell. A name
    /// found nowhere is refused: Windows would start a file of that name in this process's own folder.
    fn program_in(command: &str, path: &std::ffi::OsStr) -> Option<PathBuf> {
        let asked = Path::new(command);
        // Not a `.ps1` or an extensionless script: a terminal cannot start one.
        let mut exts = Self::exe_extensions();
        exts.retain(|e| !e.is_empty() && e != ".ps1");
        if asked.extension().is_some() {
            exts.insert(0, String::new());
        }
        let in_dir = |dir: PathBuf| {
            exts.iter()
                .map(|ext| dir.join(format!("{command}{ext}")))
                .find(|p| p.is_file())
        };
        if asked.components().count() != 1 {
            return in_dir(PathBuf::new()).or_else(|| Some(asked.to_path_buf()));
        }
        let own = std::env::var_os("PATH").unwrap_or_default();
        std::env::split_paths(path)
            .chain(std::env::split_paths(&own))
            // An empty entry names the current folder.
            .filter(|dir| !dir.as_os_str().is_empty())
            .find_map(in_dir)
    }

    /// A `.cmd`/`.bat` goes through `cmd.exe /c call`, a `.ps1` through PowerShell,
    /// and an extensionless shim to a sibling `CreateProcessW` will take.
    fn launch_prefix(path: &Path, powershell: &dyn Fn() -> String) -> (String, Vec<String>) {
        let shown = path.display().to_string();
        let ext = path
            .extension()
            .and_then(|e| e.to_str())
            .map(str::to_ascii_lowercase);
        match ext.as_deref() {
            Some("cmd" | "bat") => (
                "cmd.exe".to_owned(),
                vec!["/c".to_owned(), "call".to_owned(), shown],
            ),
            Some("ps1") => (
                powershell(),
                vec![
                    "-NoProfile".to_owned(),
                    "-ExecutionPolicy".to_owned(),
                    "Bypass".to_owned(),
                    "-File".to_owned(),
                    shown,
                ],
            ),
            Some(_) => (shown, Vec::new()),
            None => {
                for candidate in ["exe", "cmd", "bat", "ps1"] {
                    let sibling = path.with_extension(candidate);
                    if sibling.is_file() {
                        return Self::launch_prefix(&sibling, powershell);
                    }
                }
                (shown, Vec::new())
            }
        }
    }
}

impl Service for Windows {
    const USES_TASK_SCHEDULER: bool = true;
    fn file(_home: &Path, _xdg_config: Option<&Path>, _name: &str) -> Option<PathBuf> {
        None
    }
    fn definition(_exe: &Path, _args: &[String], _path: Option<&str>) -> String {
        String::new()
    }
    fn register(_file: &Path, _name: &str) -> Vec<(String, Vec<String>, bool)> {
        Vec::new()
    }
    fn unregister(_file: &Path, _name: &str) -> Vec<(String, Vec<String>, bool)> {
        Vec::new()
    }
    fn label(_file: &Path) -> String {
        "scheduled task".to_owned()
    }
}

/// `    MachineGuid    REG_SZ    <id>` from `reg query`.
fn reg_value(out: &str, name: &str) -> Option<String> {
    out.lines().find_map(|l| {
        let mut parts = l.split_whitespace();
        (parts.next() == Some(name) && parts.next()?.starts_with("REG_"))
            .then(|| parts.collect::<Vec<_>>().join(" "))
    })
}

impl Desktop for Windows {
    const OPENER: &'static str = "explorer";
    fn machine_id() -> Option<String> {
        #[cfg_attr(not(windows), allow(unused_mut))]
        let mut cmd = std::process::Command::new("reg");
        #[cfg(windows)]
        <Self as crate::Processes>::no_console(&mut cmd);
        let out = cmd
            .args([
                "query",
                r"HKLM\SOFTWARE\Microsoft\Cryptography",
                "/v",
                "MachineGuid",
            ])
            .output()
            .ok()?;
        reg_value(&String::from_utf8_lossy(&out.stdout), "MachineGuid")
    }
}

/// What key records say, as UTF-8. A character outside the BMP comes as two records, in two reads at times, and what does
/// not fit the caller's buffer waits for its next read.
#[cfg(any(windows, test))]
#[derive(Debug, Default)]
struct Typed {
    high: Option<u16>,
    ready: std::collections::VecDeque<u8>,
}

#[cfg(any(windows, test))]
impl Typed {
    fn push(&mut self, unit: u16) {
        for read in char::decode_utf16(self.high.take().into_iter().chain([unit])) {
            let c = match read {
                Ok(c) => c,
                Err(e) if e.unpaired_surrogate() == unit && unit < 0xdc00 => {
                    self.high = Some(unit);
                    continue;
                }
                Err(_) => char::REPLACEMENT_CHARACTER,
            };
            self.ready.extend(c.encode_utf8(&mut [0; 4]).bytes());
        }
    }

    fn give(&mut self, buf: &mut [u8]) -> usize {
        let n = self.ready.len().min(buf.len());
        for (to, from) in buf.iter_mut().zip(self.ready.drain(..n)) {
            *to = from;
        }
        n
    }
}

/// `bytes` after `cut` as text a console takes; a character they end inside stays in `cut`.
#[cfg(any(windows, test))]
fn console_text(cut: &mut Vec<u8>, bytes: &[u8]) -> String {
    cut.extend_from_slice(bytes);
    let mut out = String::new();
    let mut rest = &cut[..];
    let left = loop {
        match std::str::from_utf8(rest) {
            Ok(text) => {
                out.push_str(text);
                break 0;
            }
            Err(e) => {
                let (good, bad) = rest.split_at(e.valid_up_to());
                out.push_str(&String::from_utf8_lossy(good));
                let Some(wrong) = e.error_len() else {
                    break bad.len();
                };
                out.push(char::REPLACEMENT_CHARACTER);
                rest = &bad[wrong..];
            }
        }
    };
    let done = cut.len() - left;
    cut.drain(..done);
    out
}

#[cfg(windows)]
pub use here::{Hold, StdinReplies, StdoutBytes, Tree, owner_only_pipe, pipe_server_is_mine};

#[cfg(windows)]
mod here {
    use std::io;
    use std::os::windows::io::{AsRawHandle as _, FromRawHandle as _, OwnedHandle};
    use std::os::windows::process::CommandExt as _;
    use std::path::Path;
    use std::process::Command;
    use std::sync::OnceLock;
    use std::time::Duration;

    use windows_sys::Win32::Foundation::{
        CloseHandle, ERROR_ACCESS_DENIED, ERROR_INVALID_PARAMETER, FILETIME, HANDLE, HWND,
        INVALID_HANDLE_VALUE, LPARAM, LocalFree, STILL_ACTIVE, WAIT_OBJECT_0, WAIT_TIMEOUT,
    };
    use windows_sys::Win32::Security::{
        ACCESS_ALLOWED_ACE, ACL, ACL_REVISION, AddAccessAllowedAceEx, DACL_SECURITY_INFORMATION,
        GetLengthSid, GetTokenInformation, InitializeAcl, InitializeSecurityDescriptor,
        SE_DACL_PROTECTED, SECURITY_DESCRIPTOR, SetFileSecurityW, SetSecurityDescriptorControl,
        SetSecurityDescriptorDacl, TOKEN_QUERY, TOKEN_USER, TokenUser,
    };
    use windows_sys::Win32::System::Console::{
        DISABLE_NEWLINE_AUTO_RETURN, ENABLE_VIRTUAL_TERMINAL_INPUT,
        ENABLE_VIRTUAL_TERMINAL_PROCESSING, ENABLE_WINDOW_INPUT, FlushConsoleInputBuffer,
        GetConsoleMode, GetStdHandle, INPUT_RECORD, KEY_EVENT, ReadConsoleInputW, STD_ERROR_HANDLE,
        STD_INPUT_HANDLE, STD_OUTPUT_HANDLE, SetConsoleMode, WINDOW_BUFFER_SIZE_EVENT,
    };
    use windows_sys::Win32::System::JobObjects::{
        AssignProcessToJobObject, CreateJobObjectW, JOB_OBJECT_LIMIT_BREAKAWAY_OK,
        JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE, JOB_OBJECT_LIMIT_PROCESS_MEMORY,
        JOBOBJECT_EXTENDED_LIMIT_INFORMATION, JobObjectExtendedLimitInformation,
        SetInformationJobObject, TerminateJobObject,
    };
    use windows_sys::Win32::System::ProcessStatus::{
        K32GetProcessMemoryInfo, PROCESS_MEMORY_COUNTERS, PROCESS_MEMORY_COUNTERS_EX,
    };
    use windows_sys::Win32::System::Threading::{
        GetCurrentProcess, GetExitCodeProcess, GetProcessTimes, INFINITE, OpenProcess,
        OpenProcessToken, PROCESS_QUERY_LIMITED_INFORMATION, PROCESS_SET_QUOTA, PROCESS_SUSPEND_RESUME,
        PROCESS_TERMINATE, TerminateProcess, WaitForSingleObject,
    };
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        EnumWindows, GetClassNameW, GetWindowThreadProcessId, IsWindowVisible, PostMessageW,
        WM_CLOSE,
    };

    use super::{Typed, Windows, console_text};
    use crate::{
        Born, Channels, Console, Files, Lead, Limits, PrivateChannel, Processes, Stats, Terminal,
        Woke,
    };

    const CREATE_SUSPENDED: u32 = 0x0000_0004;
    const CREATE_NO_WINDOW: u32 = 0x0800_0000;
    const DETACHED_PROCESS: u32 = 0x0000_0008;
    const CREATE_NEW_PROCESS_GROUP: u32 = 0x0000_0200;
    const CREATE_BREAKAWAY_FROM_JOB: u32 = 0x0100_0000;

    /// A job handle that kills everything in it when it closes: the OS holds the
    /// rope, so the tree dies on a crash as much as on a clean exit.
    #[derive(Debug)]
    struct Job(HANDLE);

    // SAFETY: a HANDLE is a raw pointer with no thread affinity; this type only
    // ever assigns, terminates and closes it.
    unsafe impl Send for Job {}
    // SAFETY: as above.
    unsafe impl Sync for Job {}

    impl Job {
        fn new(limits: Limits) -> io::Result<Self> {
            // SAFETY: an unnamed job object; the handle is wrapped immediately.
            let job = unsafe { CreateJobObjectW(std::ptr::null(), std::ptr::null()) };
            if job.is_null() {
                return Err(io::Error::last_os_error());
            }
            let job = Job(job);
            // SAFETY: an all-zero limit struct is what the API expects to fill in.
            let mut info: JOBOBJECT_EXTENDED_LIMIT_INFORMATION = unsafe { std::mem::zeroed() };
            info.BasicLimitInformation.LimitFlags = JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE;
            if limits.allow_breakaway {
                info.BasicLimitInformation.LimitFlags |= JOB_OBJECT_LIMIT_BREAKAWAY_OK;
            }
            if let Some(bytes) = limits.memory_bytes {
                info.BasicLimitInformation.LimitFlags |= JOB_OBJECT_LIMIT_PROCESS_MEMORY;
                info.ProcessMemoryLimit = usize::try_from(bytes).unwrap_or(usize::MAX);
            }
            // SAFETY: `info` is a correctly sized limit struct for this class, and
            // the job handle is valid.
            let ok = unsafe {
                SetInformationJobObject(
                    job.0,
                    JobObjectExtendedLimitInformation,
                    std::ptr::from_ref(&info).cast(),
                    u32::try_from(std::mem::size_of::<JOBOBJECT_EXTENDED_LIMIT_INFORMATION>())
                        .unwrap_or(0),
                )
            };
            if ok == 0 {
                return Err(io::Error::last_os_error());
            }
            Ok(job)
        }

        /// Put a child started suspended in the job, then let it run.
        fn assign(&self, pid: u32) -> io::Result<()> {
            // SAFETY: `pid` names a child the caller still holds a `Child` for,
            // whose open process handle keeps the id from being reused. A handle
            // we fail to open is reported rather than used, and one we open is
            // closed exactly once.
            unsafe {
                let handle = OpenProcess(
                    PROCESS_SET_QUOTA | PROCESS_TERMINATE | PROCESS_SUSPEND_RESUME,
                    0,
                    pid,
                );
                if handle.is_null() {
                    return Err(io::Error::last_os_error());
                }
                let result = if AssignProcessToJobObject(self.0, handle) == 0 {
                    Err(io::Error::last_os_error())
                } else if NtResumeProcess(handle) < 0 {
                    Err(io::Error::other("the contained child could not be resumed"))
                } else {
                    Ok(())
                };
                CloseHandle(handle);
                result
            }
        }
    }

    /// `ProcessBasicInformation`'s answer; only the parent is read.
    #[repr(C)]
    struct Basic {
        exit_status: i32,
        peb: *mut core::ffi::c_void,
        affinity: usize,
        priority: i32,
        pid: usize,
        parent: usize,
    }

    #[link(name = "ntdll", kind = "raw-dylib")]
    // SAFETY: the signature is ntdll's own; class 0 fills a `PROCESS_BASIC_INFORMATION`.
    unsafe extern "system" {
        fn NtQueryInformationProcess(
            process: HANDLE,
            class: i32,
            into: *mut core::ffi::c_void,
            bytes: u32,
            wrote: *mut u32,
        ) -> i32;
    }

    /// That process, held open: its id is nobody else's until the handle goes. `None` when there is none.
    fn process(pid: u32, rights: u32) -> io::Result<Option<OwnedHandle>> {
        // SAFETY: the handle, when there is one, is owned from here and closed once.
        unsafe {
            let handle = OpenProcess(rights, 0, pid);
            if !handle.is_null() {
                return Ok(Some(OwnedHandle::from_raw_handle(handle)));
            }
        }
        let e = io::Error::last_os_error();
        if e.raw_os_error() == Some(ERROR_INVALID_PARAMETER as i32) {
            Ok(None)
        } else {
            Err(e)
        }
    }

    /// When a process started; `None` once it ended, though a handle still holds it.
    fn started(process: &OwnedHandle) -> io::Result<Option<u64>> {
        let zero = FILETIME {
            dwLowDateTime: 0,
            dwHighDateTime: 0,
        };
        let (mut code, mut at, mut unused) = (0u32, zero, [zero; 3]);
        let [exit, kernel, user] = &mut unused;
        // SAFETY: a live handle and live out-parameters.
        unsafe {
            if GetExitCodeProcess(process.as_raw_handle(), &mut code) == 0
                || GetProcessTimes(process.as_raw_handle(), &mut at, exit, kernel, user) == 0
            {
                return Err(io::Error::last_os_error());
            }
        }
        Ok((code == STILL_ACTIVE as u32)
            .then_some(u64::from(at.dwHighDateTime) << 32 | u64::from(at.dwLowDateTime)))
    }

    /// Every visible window that is a program's own, with its process.
    fn visible_windows() -> io::Result<Vec<(HWND, u32)>> {
        unsafe extern "system" fn each(window: HWND, into: LPARAM) -> i32 {
            let mut class = [0u16; 64];
            // SAFETY: `into` is the list below, alive during the call; the rest are plain queries.
            unsafe {
                if IsWindowVisible(window) == 0 {
                    return 1;
                }
                let n = GetClassNameW(window, class.as_mut_ptr(), class.len() as i32);
                let class = String::from_utf16_lossy(&class[..usize::try_from(n).unwrap_or(0)]);
                // The system says a console's window is the window of the program that runs in it.
                if !matches!(class.as_str(), "ConsoleWindowClass" | "PseudoConsoleWindow") {
                    let mut pid = 0;
                    GetWindowThreadProcessId(window, &mut pid);
                    (*(into as *mut Vec<(HWND, u32)>)).push((window, pid));
                }
            }
            1
        }
        let mut all: Vec<(HWND, u32)> = Vec::new();
        // SAFETY: the callback has the signature asked for and gets a list that outlives the call.
        if unsafe { EnumWindows(Some(each), std::ptr::from_mut(&mut all) as LPARAM) } == 0 {
            let e = io::Error::last_os_error();
            // 0: a desktop with no window at all.
            if e.raw_os_error() != Some(0) {
                return Err(e);
            }
        }
        Ok(all)
    }

    // Resumes every thread of a process: std keeps the main thread's handle to
    // itself (`ChildExt::main_thread_handle` is unstable) and tokio hides std's child.
    // SAFETY: the signature is ntdll's own (`NTSTATUS NtResumeProcess(HANDLE)`).
    #[link(name = "ntdll", kind = "raw-dylib")]
    unsafe extern "system" {
        fn NtResumeProcess(process: HANDLE) -> i32;
    }

    impl Drop for Job {
        fn drop(&mut self) {
            if !self.0.is_null() && self.0 != INVALID_HANDLE_VALUE {
                // SAFETY: the handle is ours and closed exactly once. Closing it
                // is what kills the tree, by KILL_ON_JOB_CLOSE.
                unsafe {
                    CloseHandle(self.0);
                }
            }
        }
    }

    /// The job, made before the spawn so a failure stops it.
    #[derive(Debug)]
    pub struct Hold(Job);

    impl Hold {
        /// Take hold of the child that was just started.
        ///
        /// # Errors
        ///
        /// The child cannot be assigned to its job.
        pub fn attach(self, pid: Option<u32>) -> io::Result<Tree> {
            if let Some(pid) = pid {
                self.0.assign(pid)?;
            }
            Ok(Tree(self.0))
        }
    }

    /// The grip on one spawned tree. Dropping it kills the tree.
    #[derive(Debug)]
    pub struct Tree(Job);

    impl Tree {
        /// Kill the child and everything it spawned, now.
        pub fn kill(&self) {
            // SAFETY: the handle is ours and open; an empty job is a no-op.
            unsafe {
                TerminateJobObject((self.0).0, 1);
            }
        }

        /// The leader was reaped. Nothing to do: the job is a handle, never an
        /// id that can be reused, and what is left in it dies when it closes.
        pub fn reaped(&self) {}
    }

    /// The process-wide job, held until the process ends. Never dropped: dropping
    /// closes the handle, which would kill this process with its children.
    static SELF_JOB: OnceLock<Job> = OnceLock::new();

    impl Processes for Windows {
        const ENFORCES_MEMORY: bool = true;
        const DETACH_NEEDS_HOP: bool = true;

        fn no_console(cmd: &mut Command) {
            cmd.creation_flags(CREATE_NO_WINDOW);
        }

        fn share_console(cmd: &mut Command) {
            cmd.creation_flags(0);
        }

        fn isolate(cmd: &mut Command, _lead: Lead, limits: Limits) {
            let console = match limits.console {
                Console::Hidden => CREATE_NO_WINDOW,
                Console::Detached => DETACHED_PROCESS,
                Console::Shared => 0,
            };
            // Suspended until `Hold::attach` puts it in its job: a grandchild
            // started before that would escape it.
            cmd.creation_flags(CREATE_SUSPENDED | console);
        }

        fn hold(limits: Limits) -> io::Result<Hold> {
            Job::new(limits).map(Hold)
        }

        fn contain_self() -> io::Result<()> {
            if SELF_JOB.get().is_some() {
                return Ok(());
            }
            let job = Job::new(Limits {
                allow_breakaway: true,
                ..Limits::default()
            })?;
            // SAFETY: the pseudo-handle of the current process needs no closing,
            // and `job` is a valid job handle we own.
            if unsafe { AssignProcessToJobObject(job.0, GetCurrentProcess()) } == 0 {
                return Err(io::Error::last_os_error());
            }
            let _ = SELF_JOB.set(job);
            Ok(())
        }

        fn born(pid: u32) -> io::Result<Option<Born>> {
            let Some(process) = process(pid, PROCESS_QUERY_LIMITED_INFORMATION)? else {
                return Ok(None);
            };
            let Some(started) = started(&process)? else {
                return Ok(None);
            };
            // SAFETY: an all-zero struct of integers and a pointer is a valid one.
            let mut basic: Basic = unsafe { std::mem::zeroed() };
            // SAFETY: a live handle, and a live struct of the class asked for with its own size.
            let status = unsafe {
                NtQueryInformationProcess(
                    process.as_raw_handle(),
                    0,
                    std::ptr::from_mut(&mut basic).cast(),
                    std::mem::size_of::<Basic>() as u32,
                    std::ptr::null_mut(),
                )
            };
            if status < 0 {
                return Err(io::Error::other("the process does not say its parent"));
            }
            Ok(Some(Born {
                parent: u32::try_from(basic.parent).unwrap_or(0),
                started,
            }))
        }

        fn end_process(pid: u32, started_at: u64, _now: bool) -> io::Result<()> {
            let Some(process) =
                process(pid, PROCESS_TERMINATE | PROCESS_QUERY_LIMITED_INFORMATION)?
            else {
                return Ok(());
            };
            // On the handle that ends it: its id cannot become another process's in between.
            if started(&process)? != Some(started_at) {
                return Ok(());
            }
            // SAFETY: a live handle opened with the right to end it.
            if unsafe { TerminateProcess(process.as_raw_handle(), 1) } == 0 {
                let e = io::Error::last_os_error();
                // The right was given with the handle: refused now means that it is ending already.
                if e.raw_os_error() != Some(ERROR_ACCESS_DENIED as i32) {
                    return Err(e);
                }
            }
            Ok(())
        }

        fn windows() -> io::Result<Vec<u32>> {
            Ok(visible_windows()?.into_iter().map(|(_, pid)| pid).collect())
        }

        fn ask_close(pid: u32, started_at: u64) -> io::Result<()> {
            // Held until the messages are sent, for the same reason.
            let Some(process) = process(pid, PROCESS_QUERY_LIMITED_INFORMATION)? else {
                return Ok(());
            };
            if started(&process)? != Some(started_at) {
                return Ok(());
            }
            for (window, _) in visible_windows()?.into_iter().filter(|(_, p)| *p == pid) {
                // SAFETY: a posted message; a window gone since is an error, not a fault.
                if unsafe { PostMessageW(window, WM_CLOSE, 0, 0) } == 0 {
                    let e = io::Error::last_os_error();
                    if e.raw_os_error() == Some(ERROR_ACCESS_DENIED as i32) {
                        return Err(e);
                    }
                }
            }
            Ok(())
        }

        fn detach(cmd: &mut Command, breakaway: bool) {
            let mut flags = DETACHED_PROCESS | CREATE_NEW_PROCESS_GROUP | CREATE_NO_WINDOW;
            if breakaway {
                flags |= CREATE_BREAKAWAY_FROM_JOB;
            }
            cmd.creation_flags(flags);
        }
    }

    // `LocalAlloc` lives behind windows-sys' `Win32_System_Memory`, which this crate does not turn on:
    // the ACL must come from the local heap, as `LocalFree` (and interprocess's descriptor) frees it.
    #[link(name = "kernel32", kind = "raw-dylib")]
    unsafe extern "system" {
        fn LocalAlloc(flags: u32, bytes: usize) -> *mut core::ffi::c_void;
    }
    const LPTR: u32 = 0x0040;
    /// `FILE_ALL_ACCESS` (`Win32_Storage_FileSystem`, not turned on here); a pipe is a file object too.
    const FILE_ALL_ACCESS: u32 = 0x001F_01FF;
    /// `SECURITY_DESCRIPTOR_REVISION` (`Win32_System_SystemServices`, not turned on here).
    const SD_REVISION: u32 = 1;

    /// An ACL with one entry, full access for this process's user, on the local heap: the caller
    /// frees it with `LocalFree`, or hands it to a descriptor that does.
    pub(super) fn owner_only_acl() -> io::Result<*mut ACL> {
        // SAFETY: every out-parameter is a live local; the token is closed once; the TOKEN_USER is
        // read from a buffer of the size the system asked for, aligned for it (u64 words).
        unsafe {
            let mut token: HANDLE = std::ptr::null_mut();
            if OpenProcessToken(GetCurrentProcess(), TOKEN_QUERY, &mut token) == 0 {
                return Err(io::Error::last_os_error());
            }
            let mut len = 0u32;
            GetTokenInformation(token, TokenUser, std::ptr::null_mut(), 0, &mut len);
            let mut buf = vec![0u64; (len as usize).div_ceil(8)];
            let ok = GetTokenInformation(token, TokenUser, buf.as_mut_ptr().cast(), len, &mut len);
            CloseHandle(token);
            if ok == 0 {
                return Err(io::Error::last_os_error());
            }
            let sid = (*buf.as_ptr().cast::<TOKEN_USER>()).User.Sid;
            let size = std::mem::size_of::<ACL>() + std::mem::size_of::<ACCESS_ALLOWED_ACE>()
                - std::mem::size_of::<u32>()
                + GetLengthSid(sid) as usize;
            let acl = LocalAlloc(LPTR, size).cast::<ACL>();
            if acl.is_null() {
                return Err(io::Error::last_os_error());
            }
            let size = u32::try_from(size).unwrap_or(u32::MAX);
            if InitializeAcl(acl, size, ACL_REVISION) == 0
                || AddAccessAllowedAceEx(acl, ACL_REVISION, 0, FILE_ALL_ACCESS, sid) == 0
            {
                let e = io::Error::last_os_error();
                LocalFree(acl.cast());
                return Err(e);
            }
            Ok(acl)
        }
    }

    /// The user SID of `process`'s token, copied out as bytes.
    fn user_sid(process: HANDLE) -> io::Result<Vec<u8>> {
        // SAFETY: as in `owner_only_acl`; the SID is read within the buffer the system filled, for
        // the length it reports.
        unsafe {
            let mut token: HANDLE = std::ptr::null_mut();
            if OpenProcessToken(process, TOKEN_QUERY, &mut token) == 0 {
                return Err(io::Error::last_os_error());
            }
            let mut len = 0u32;
            GetTokenInformation(token, TokenUser, std::ptr::null_mut(), 0, &mut len);
            let mut buf = vec![0u64; (len as usize).div_ceil(8)];
            let ok = GetTokenInformation(token, TokenUser, buf.as_mut_ptr().cast(), len, &mut len);
            CloseHandle(token);
            if ok == 0 {
                return Err(io::Error::last_os_error());
            }
            let sid = (*buf.as_ptr().cast::<TOKEN_USER>()).User.Sid;
            Ok(std::slice::from_raw_parts(sid.cast::<u8>(), GetLengthSid(sid) as usize).to_vec())
        }
    }

    const SQUATTED: &str = "another account's program answers on Orrery's pipe: sign that account out or restart, then `orrery node up`";

    /// `Ok` when the server's user is this process's user (audit S12): a squatter that took the pipe
    /// name first is refused, never talked to.
    pub(super) fn same_user(server: &[u8], me: &[u8]) -> io::Result<()> {
        if server == me {
            Ok(())
        } else {
            Err(io::Error::new(io::ErrorKind::PermissionDenied, SQUATTED))
        }
    }

    /// Whether process `pid` (a pipe's server) runs as this user. Fails closed: a process that
    /// cannot be opened or read is refused.
    ///
    /// # Errors
    ///
    /// Another user's process, or one whose user cannot be read.
    pub fn pipe_server_is_mine(pid: u32) -> io::Result<()> {
        // SAFETY: the pseudo-handle needs no closing.
        let me = user_sid(unsafe { GetCurrentProcess() })?;
        // SAFETY: a query-only handle, closed once below.
        let process = unsafe { OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid) };
        if process.is_null() {
            let e = io::Error::last_os_error();
            return Err(io::Error::new(
                io::ErrorKind::PermissionDenied,
                format!("{SQUATTED} ({e})"),
            ));
        }
        let server = user_sid(process);
        // SAFETY: opened above, closed once.
        unsafe { CloseHandle(process) };
        let server = server.map_err(|e| {
            io::Error::new(io::ErrorKind::PermissionDenied, format!("{SQUATTED} ({e})"))
        })?;
        same_user(&server, &me)
    }

    /// A descriptor for the node's pipe (audit S12): only this user may open it, nothing inherited.
    /// For `ListenerOptionsExt::security_descriptor` wherever a pipe is listened on.
    ///
    /// # Errors
    ///
    /// The user's token cannot be read.
    pub fn owner_only_pipe()
    -> io::Result<interprocess::os::windows::security_descriptor::SecurityDescriptor> {
        use interprocess::os::windows::security_descriptor::{
            AsSecurityDescriptorMutExt as _, SecurityDescriptor,
        };
        let mut sd = SecurityDescriptor::new()?;
        let acl = owner_only_acl()?;
        // SAFETY: a well-formed ACL from the local heap, owned by nobody else: `sd` frees it.
        unsafe { sd.set_dacl(acl.cast(), false) }.inspect_err(|_| {
            // SAFETY: not taken by `sd` when setting failed.
            unsafe { LocalFree(acl.cast()) };
        })?;
        sd.set_control(SE_DACL_PROTECTED, SE_DACL_PROTECTED)?;
        Ok(sd)
    }

    impl Files for Windows {
        const DIRS_STAY_HELD: bool = true;
        fn on_a_share(path: &Path) -> bool {
            use std::path::{Component, Prefix};
            use windows_sys::Win32::Storage::FileSystem::GetDriveTypeW;
            /// `DRIVE_REMOTE`.
            const REMOTE: u32 = 4;
            let Some(Component::Prefix(prefix)) = path.components().next() else {
                return false;
            };
            match prefix.kind() {
                Prefix::UNC(..) | Prefix::VerbatimUNC(..) => true,
                Prefix::Disk(letter) | Prefix::VerbatimDisk(letter) => {
                    let root = [u16::from(letter), u16::from(b':'), u16::from(b'\\'), 0];
                    // SAFETY: a NUL-ended string this function owns, read during the call alone.
                    unsafe { GetDriveTypeW(root.as_ptr()) == REMOTE }
                }
                _ => false,
            }
        }
        /// Owner-only: one entry for this user, inheritance from the folder cut (audit S18).
        fn restrict(path: &Path) -> io::Result<()> {
            use std::os::windows::ffi::OsStrExt as _;
            let wide: Vec<u16> = path.as_os_str().encode_wide().chain([0]).collect();
            let acl = owner_only_acl()?;
            // SAFETY: `sd` is a live local initialised before use; `acl` outlives the call and is
            // freed once; `wide` is NUL-terminated.
            unsafe {
                let mut sd: SECURITY_DESCRIPTOR = std::mem::zeroed();
                let psd = std::ptr::from_mut(&mut sd).cast();
                let ok = InitializeSecurityDescriptor(psd, SD_REVISION) != 0
                    && SetSecurityDescriptorDacl(psd, 1, acl, 0) != 0
                    && SetSecurityDescriptorControl(psd, SE_DACL_PROTECTED, SE_DACL_PROTECTED) != 0
                    && SetFileSecurityW(wide.as_ptr(), DACL_SECURITY_INFORMATION, psd) != 0;
                let e = io::Error::last_os_error();
                LocalFree(acl.cast());
                if ok { Ok(()) } else { Err(e) }
            }
        }
        /// As on Unix: a new file (it fails when one is there), owner-only before a byte is written.
        fn create_private(path: &Path, text: &str) -> io::Result<()> {
            use std::io::Write as _;
            let mut file = std::fs::OpenOptions::new()
                .write(true)
                .create_new(true)
                .open(path)?;
            if let Err(e) = Self::restrict(path) {
                drop(file);
                let _ = std::fs::remove_file(path);
                return Err(e);
            }
            file.write_all(text.as_bytes())
        }
        fn set_executable(_path: &Path) -> io::Result<()> {
            Ok(())
        }
        fn is_executable(_path: &Path) -> bool {
            false
        }
        /// A symlink, else a directory junction: a symlink needs Developer Mode
        /// or an elevated shell (error 1314), a junction needs neither.
        fn symlink_dir(target: &Path, link: &Path) -> io::Result<()> {
            match std::os::windows::fs::symlink_dir(target, link) {
                Err(e) if e.raw_os_error() == Some(1314) => junction(target, link),
                other => other,
            }
        }
        fn remove_symlink(path: &Path) -> io::Result<()> {
            std::fs::remove_dir(path).or_else(|_| std::fs::remove_file(path))
        }
        fn link_or_note(target: &Path, link: &Path) -> io::Result<()> {
            std::fs::write(link, target.display().to_string())
        }
    }

    /// `link` as a junction to `target`, through `mklink /J` with no window.
    /// shortcut: shells out because windows-sys here lacks the IO features for
    /// `FSCTL_SET_REPARSE_POINT`; add them to drop `cmd`.
    pub(super) fn junction(target: &Path, link: &Path) -> io::Result<()> {
        // A junction's target must be absolute; a relative one points nowhere.
        let target = std::path::absolute(target)?;
        let (t, l) = (target.to_string_lossy(), link.to_string_lossy());
        if t.contains(['%', '"']) || l.contains(['%', '"']) {
            return Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                format!(
                    "cannot link `{l}` to `{t}`: a path holding `%` or `\"` cannot be passed to `mklink`; move the folder, or turn on Developer Mode so a symlink is made instead"
                ),
            ));
        }
        let out = Command::new("cmd")
            .raw_arg(format!("/C mklink /J \"{l}\" \"{t}\""))
            .creation_flags(CREATE_NO_WINDOW)
            .output()?;
        if out.status.success() {
            return Ok(());
        }
        let why = String::from_utf8_lossy(&out.stderr).trim().to_owned();
        Err(io::Error::other(format!(
            "cannot link `{l}` to `{t}`: {}",
            if why.is_empty() {
                "mklink /J failed"
            } else {
                why.as_str()
            }
        )))
    }

    impl Stats for Windows {
        /// Private bytes: what the process committed that no other process shares.
        fn private_bytes(pid: u32) -> Option<u64> {
            // SAFETY: a null handle is checked before use and closed exactly once;
            // `counters` is a live, correctly sized out-parameter whose `cb` says so.
            unsafe {
                let handle = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid);
                if handle.is_null() {
                    return None;
                }
                let mut counters: PROCESS_MEMORY_COUNTERS_EX = std::mem::zeroed();
                let size = u32::try_from(std::mem::size_of::<PROCESS_MEMORY_COUNTERS_EX>()).ok()?;
                counters.cb = size;
                let ok = K32GetProcessMemoryInfo(
                    handle,
                    std::ptr::from_mut(&mut counters).cast::<PROCESS_MEMORY_COUNTERS>(),
                    size,
                );
                CloseHandle(handle);
                (ok != 0).then_some(counters.PrivateUsage as u64)
            }
        }
    }

    impl Channels for Windows {
        fn private(unique: &str, _file: &str) -> io::Result<PrivateChannel> {
            Ok(PrivateChannel {
                name: unique.to_owned(),
                dir: None,
            })
        }
        fn name(name: &str) -> io::Result<interprocess::local_socket::Name<'_>> {
            use interprocess::local_socket::{GenericNamespaced, ToNsName as _};
            name.to_ns_name::<GenericNamespaced>()
        }
        fn shared_name(
            name: &str,
            _listening: bool,
        ) -> io::Result<interprocess::local_socket::Name<'static>> {
            use interprocess::local_socket::{GenericNamespaced, ToNsName as _};
            name.to_owned().to_ns_name::<GenericNamespaced>()
        }
    }

    impl Terminal for Windows {
        const TRUECOLOR_DEFAULT: bool = true;
        const CLIENT_SHARES_GROUP: bool = false;

        fn stderr_takes_escapes() -> bool {
            // SAFETY: plain queries on this process's own stderr handle.
            unsafe {
                let h = GetStdHandle(STD_ERROR_HANDLE);
                let mut mode = 0;
                GetConsoleMode(h, &mut mode) != 0
                    && SetConsoleMode(h, mode | ENABLE_VIRTUAL_TERMINAL_PROCESSING) != 0
            }
        }
    }

    fn stdin_handle() -> Option<HANDLE> {
        // SAFETY: plain query.
        let h = unsafe { GetStdHandle(STD_INPUT_HANDLE) };
        (!h.is_null() && h != INVALID_HANDLE_VALUE).then_some(h)
    }

    /// Reads the terminal's replies from stdin with a deadline. Create it after
    /// raw mode is on and drop it before the key reader starts: it switches the
    /// console to virtual-terminal input for its lifetime and, on drop, restores
    /// the mode and discards whatever reply bytes are left unread.
    #[derive(Debug)]
    pub struct StdinReplies {
        saved: Option<u32>,
        typed: Typed,
    }

    impl Default for StdinReplies {
        fn default() -> Self {
            Self::new()
        }
    }

    impl StdinReplies {
        /// Ready to read: virtual-terminal input on, if stdin is a console.
        #[must_use]
        pub fn new() -> Self {
            let saved = stdin_handle().and_then(|h| {
                let mut mode = 0u32;
                // SAFETY: `mode` is a valid out pointer.
                if unsafe { GetConsoleMode(h, &mut mode) } == 0 {
                    return None;
                }
                let wanted = mode | ENABLE_VIRTUAL_TERMINAL_INPUT | ENABLE_WINDOW_INPUT;
                // SAFETY: plain call.
                unsafe { SetConsoleMode(h, wanted) };
                Some(mode)
            });
            Self {
                saved,
                typed: Typed::default(),
            }
        }

        /// `Ok(0)` when nothing arrived in time.
        ///
        /// # Errors
        ///
        /// Never on Windows.
        pub fn read_timeout(&mut self, buf: &mut [u8], timeout: Duration) -> io::Result<usize> {
            if self.saved.is_none() {
                return Ok(0);
            }
            // The wait wakes for every console event (focus, resize), most of which
            // carry no character: keep waiting until bytes come or time is up.
            let end = std::time::Instant::now() + timeout;
            loop {
                let n = self.typed.give(buf);
                if n > 0 {
                    return Ok(n);
                }
                let left = end.saturating_duration_since(std::time::Instant::now());
                if left.is_zero() || read_keys(&mut self.typed, millis(left)).is_err() {
                    return Ok(0);
                }
            }
        }

        /// Wait for bytes or a new window size, `limit` at most, for ever without one.
        ///
        /// # Errors
        ///
        /// The console cannot be read.
        pub fn wait(&mut self, buf: &mut [u8], limit: Option<Duration>) -> io::Result<Woke> {
            if self.saved.is_none() {
                return Ok(Woke::End);
            }
            let end = limit.map(|l| std::time::Instant::now() + l);
            loop {
                let n = self.typed.give(buf);
                if n > 0 {
                    return Ok(Woke::Bytes(n));
                }
                let ms = match end {
                    None => INFINITE,
                    Some(end) => {
                        let left = end.saturating_duration_since(std::time::Instant::now());
                        if left.is_zero() {
                            return Ok(Woke::Quiet);
                        }
                        millis(left)
                    }
                };
                if read_keys(&mut self.typed, ms)? {
                    return Ok(Woke::Resized);
                }
            }
        }
    }

    /// A wait of `left`, never none at all.
    fn millis(left: Duration) -> u32 {
        u32::try_from(left.as_millis())
            .unwrap_or(u32::MAX - 1)
            .max(1)
    }

    impl Drop for StdinReplies {
        fn drop(&mut self) {
            if let (Some(mode), Some(h)) = (self.saved.take(), stdin_handle()) {
                // SAFETY: plain calls.
                unsafe {
                    FlushConsoleInputBuffer(h);
                    SetConsoleMode(h, mode);
                }
            }
        }
    }

    /// Wait up to `ms`, then take the characters of the key records waiting. Whether the window's size changed.
    fn read_keys(typed: &mut Typed, ms: u32) -> io::Result<bool> {
        let Some(h) = stdin_handle() else {
            return Err(io::ErrorKind::NotFound.into());
        };
        // SAFETY: plain wait.
        match unsafe { WaitForSingleObject(h, ms) } {
            WAIT_OBJECT_0 => {}
            WAIT_TIMEOUT => return Ok(false),
            _ => return Err(io::Error::last_os_error()),
        }
        // SAFETY: an all-zero INPUT_RECORD is a valid value.
        let mut recs: [INPUT_RECORD; 64] = unsafe { std::mem::zeroed() };
        let mut got = 0u32;
        // SAFETY: `recs` holds 64 records and `got` is a valid out pointer. The
        // wait said input is there, so this does not block.
        if unsafe { ReadConsoleInputW(h, recs.as_mut_ptr(), 64, &mut got) } == 0 {
            return Err(io::Error::last_os_error());
        }
        let mut resized = false;
        for r in &recs[..got as usize] {
            if u32::from(r.EventType) == WINDOW_BUFFER_SIZE_EVENT {
                resized = true;
            }
            if u32::from(r.EventType) == KEY_EVENT {
                // SAFETY: EventType says the union holds a key event.
                let k = unsafe { r.Event.KeyEvent };
                // SAFETY: the character is a plain u16 in the union.
                let c = unsafe { k.uChar.UnicodeChar };
                if k.bKeyDown != 0 && c != 0 {
                    typed.push(c);
                }
            }
        }
        Ok(resized)
    }

    /// Stdout for another terminal's bytes: escapes are read and a line feed only goes down, as in any terminal, until
    /// it is dropped.
    #[derive(Debug)]
    pub struct StdoutBytes {
        saved: Option<u32>,
        cut: Vec<u8>,
    }

    impl Default for StdoutBytes {
        fn default() -> Self {
            Self::new()
        }
    }

    impl StdoutBytes {
        /// Ready to write.
        #[must_use]
        pub fn new() -> Self {
            let mut mode = 0;
            // SAFETY: plain calls on this process's own stdout handle; `mode` is a valid out pointer.
            let saved = unsafe {
                let h = GetStdHandle(STD_OUTPUT_HANDLE);
                (GetConsoleMode(h, &mut mode) != 0).then(|| {
                    let wanted =
                        mode | ENABLE_VIRTUAL_TERMINAL_PROCESSING | DISABLE_NEWLINE_AUTO_RETURN;
                    SetConsoleMode(h, wanted);
                    mode
                })
            };
            Self {
                saved,
                cut: Vec::new(),
            }
        }

        /// Write `bytes` and flush them. A console refuses what is not UTF-8: that is replaced.
        ///
        /// # Errors
        ///
        /// Stdout does not take them: the terminal is gone.
        pub fn write(&mut self, bytes: &[u8]) -> io::Result<()> {
            use std::io::Write as _;
            let text = console_text(&mut self.cut, bytes);
            let mut out = io::stdout().lock();
            out.write_all(text.as_bytes())?;
            out.flush()
        }
    }

    impl Drop for StdoutBytes {
        fn drop(&mut self) {
            if let Some(mode) = self.saved {
                // SAFETY: plain calls on this process's own stdout handle.
                unsafe {
                    SetConsoleMode(GetStdHandle(STD_OUTPUT_HANDLE), mode);
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn key_records_keep_emoji_and_what_does_not_fit() {
        let all = |typed: &mut Typed| {
            let mut buf = [0u8; 64];
            let n = typed.give(&mut buf);
            String::from_utf8(buf[..n].to_vec()).unwrap()
        };
        let mut typed = Typed::default();
        // In one read.
        "a🚀é".encode_utf16().for_each(|u| typed.push(u));
        assert_eq!(all(&mut typed), "a🚀é");
        // Cut between its two records.
        let [high, low] = "🚀".encode_utf16().collect::<Vec<_>>()[..] else {
            panic!("two records");
        };
        typed.push(high);
        assert_eq!(all(&mut typed), "", "half a character is not given");
        typed.push(low);
        assert_eq!(all(&mut typed), "🚀");
        // Half of one that never ends is replaced, and what follows is kept.
        typed.push(high);
        typed.push(u16::from(b'b'));
        assert_eq!(all(&mut typed), "\u{FFFD}b");
        // A small buffer loses nothing.
        "éclair 🚀".encode_utf16().for_each(|u| typed.push(u));
        let (mut out, mut buf) = (Vec::new(), [0u8; 3]);
        loop {
            match typed.give(&mut buf) {
                0 => break,
                n => out.extend_from_slice(&buf[..n]),
            }
        }
        assert_eq!(String::from_utf8(out).unwrap(), "éclair 🚀");
    }

    #[test]
    fn a_console_is_given_whole_characters_only() {
        let mut cut = Vec::new();
        let rocket = "🚀".as_bytes();
        assert_eq!(
            console_text(&mut cut, &[b"a\xffb", &rocket[..2]].concat()),
            "a\u{FFFD}b"
        );
        assert_eq!(console_text(&mut cut, &rocket[2..]), "🚀");
        assert!(cut.is_empty());
    }

    #[test]
    fn windows_triple_and_shell() {
        assert_eq!(Windows::triple("x86_64"), "x86_64-pc-windows-msvc");
        assert_eq!(Windows::LINE, ("cmd", "/C"));
        assert_eq!(Windows::script("pnpm"), "pnpm.cmd");
    }

    #[test]
    fn verbatim_paths_reduce_to_their_plain_form() {
        if cfg!(windows) {
            assert_eq!(Windows::plain(Path::new(r"\\?\C:\a")), Path::new(r"C:\a"));
        }
        assert_eq!(Windows::for_git(r"\\?\C:\a\b".into()), "C:/a/b");
    }

    /// Audit S12: a pipe this process serves passes the dial check; a server whose user SID differs
    /// (a fabricated one here) is refused with the fix.
    #[cfg(windows)]
    #[test]
    fn a_pipe_is_trusted_only_when_served_by_this_user() {
        use interprocess::local_socket::{
            GenericNamespaced, ListenerOptions, Stream, ToNsName as _, traits::Stream as _,
        };
        let name = format!("orrery-s12-{}", std::process::id());
        let _listener = ListenerOptions::new()
            .name(name.as_str().to_ns_name::<GenericNamespaced>().unwrap())
            .create_sync()
            .unwrap();
        let client =
            Stream::connect(name.as_str().to_ns_name::<GenericNamespaced>().unwrap()).unwrap();
        crate::served_by_this_user(&client).expect("our own pipe passes");

        // S-1-5-21-1-2-3-1001 against S-1-5-21-1-2-3-1002: same shape, another account.
        let sid = |rid: u8| {
            let mut s = vec![
                1u8, 5, 0, 0, 0, 0, 0, 5, 21, 0, 0, 0, 1, 0, 0, 0, 2, 0, 0, 0, 3, 0, 0, 0, 0, 3, 0,
                0,
            ];
            s[24] = rid;
            s
        };
        assert!(here::same_user(&sid(0xE9), &sid(0xE9)).is_ok());
        let refused = here::same_user(&sid(0xEA), &sid(0xE9)).unwrap_err();
        assert_eq!(refused.kind(), std::io::ErrorKind::PermissionDenied);
        assert!(refused.to_string().contains("orrery node up"));
    }

    /// `orrery install --link` without Developer Mode: a junction is read
    /// through like the folder, and a path `cmd` would expand is refused.
    #[cfg(windows)]
    #[test]
    fn a_junction_reads_through_without_privilege() {
        let root = std::env::temp_dir().join(format!("orrery-junction-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        let target = root.join("ext");
        std::fs::create_dir_all(&target).unwrap();
        std::fs::write(target.join("orrery.toml"), "id").unwrap();
        let link = root.join("linked");
        here::junction(&target, &link).unwrap();
        assert_eq!(
            std::fs::read_to_string(link.join("orrery.toml")).unwrap(),
            "id"
        );
        std::fs::remove_dir(&link).unwrap();
        assert!(
            target.join("orrery.toml").exists(),
            "removing the link keeps the folder"
        );
        let refused = here::junction(&target, &root.join("100%")).unwrap_err();
        assert_eq!(refused.kind(), std::io::ErrorKind::InvalidInput);
        let _ = std::fs::remove_dir_all(&root);
    }

    /// Audit S18: a private file holds one entry (this user), inheritance cut; it is never overwritten.
    #[cfg(windows)]
    #[test]
    fn a_private_file_is_owner_only() {
        use crate::Files as _;
        use windows_sys::Win32::Security::{
            ACL, DACL_SECURITY_INFORMATION, GetFileSecurityW, GetSecurityDescriptorControl,
            GetSecurityDescriptorDacl, SE_DACL_PROTECTED,
        };
        let root = std::env::temp_dir().join(format!("orrery-private-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(&root).unwrap();
        let file = root.join("node.key");
        Windows::create_private(&file, "secret").unwrap();
        assert_eq!(std::fs::read_to_string(&file).unwrap(), "secret");
        assert!(
            Windows::create_private(&file, "again").is_err(),
            "an existing file is kept"
        );
        let wide: Vec<u16> = {
            use std::os::windows::ffi::OsStrExt as _;
            file.as_os_str().encode_wide().chain([0]).collect()
        };
        let mut buf = vec![0u64; 512];
        let (mut need, mut control, mut rev) = (0u32, 0u16, 0u32);
        let (mut present, mut defaulted, mut dacl) = (0, 0, std::ptr::null_mut::<ACL>());
        // SAFETY: live out-parameters; the buffer is 4 KiB, aligned, and its length is passed.
        let aces = unsafe {
            assert_ne!(
                GetFileSecurityW(
                    wide.as_ptr(),
                    DACL_SECURITY_INFORMATION,
                    buf.as_mut_ptr().cast(),
                    4096,
                    &mut need
                ),
                0
            );
            let sd = buf.as_mut_ptr().cast();
            assert_ne!(GetSecurityDescriptorControl(sd, &mut control, &mut rev), 0);
            assert_ne!(
                GetSecurityDescriptorDacl(sd, &mut present, &mut dacl, &mut defaulted),
                0
            );
            assert!(present != 0 && !dacl.is_null(), "a DACL is set");
            (*dacl).AceCount
        };
        assert_eq!(aces, 1, "this user only");
        assert_ne!(
            control & SE_DACL_PROTECTED,
            0,
            "nothing inherited from the folder"
        );
        let _ = std::fs::remove_dir_all(&root);
    }

    /// Audit S12: the pipe's descriptor carries a protected DACL of one entry.
    #[cfg(windows)]
    #[test]
    fn the_pipe_descriptor_is_owner_only() {
        use interprocess::os::windows::security_descriptor::AsSecurityDescriptorExt as _;
        let sd = owner_only_pipe().unwrap();
        let (dacl, _) = sd.dacl().unwrap().expect("a DACL");
        // SAFETY: the DACL `sd` owns, alive while `sd` is.
        assert_eq!(
            unsafe { (*dacl.cast::<windows_sys::Win32::Security::ACL>()).AceCount },
            1
        );
        let (control, _) = sd.control_and_revision().unwrap();
        assert_ne!(control & windows_sys::Win32::Security::SE_DACL_PROTECTED, 0);
    }

    /// An id used again must never be ended: same pid, another start, and the process goes on.
    #[cfg(windows)]
    #[test]
    fn a_process_with_another_start_is_not_ended() {
        use crate::Processes as _;
        let mut child = std::process::Command::new("ping")
            .args(["-n", "20", "127.0.0.1"])
            .stdout(std::process::Stdio::null())
            .spawn()
            .unwrap();
        let born = Windows::born(child.id()).unwrap().expect("it runs");
        assert_eq!(born.parent, std::process::id());
        Windows::end_process(child.id(), born.started + 1, true).unwrap();
        std::thread::sleep(std::time::Duration::from_millis(300));
        let went_on = child.try_wait().unwrap().is_none();
        // Its own child, with its own start.
        Windows::end_process(child.id(), born.started, true).unwrap();
        child.wait().unwrap();
        assert!(went_on, "ended with a start that is not its own");
        // `child` still holds it open: ended is ended, whatever holds it.
        assert_eq!(Windows::born(child.id()).unwrap(), None);
    }

    /// The only window asked to close is this test's own, off the screen.
    #[cfg(windows)]
    #[test]
    fn a_window_is_seen_and_asked_to_close() {
        use crate::Processes as _;
        use windows_sys::Win32::UI::WindowsAndMessaging::{
            CreateWindowExW, DestroyWindow, MSG, PM_REMOVE, PeekMessageW, WM_CLOSE,
            WS_EX_NOACTIVATE, WS_EX_TOOLWINDOW, WS_POPUP, WS_VISIBLE,
        };
        let me = std::process::id();
        let born = Windows::born(me).unwrap().expect("it runs");
        let class: Vec<u16> = "STATIC\0".encode_utf16().collect();
        // SAFETY: a system class, no parent, no menu; the window is destroyed below by the thread that made it.
        let window = unsafe {
            CreateWindowExW(
                WS_EX_NOACTIVATE | WS_EX_TOOLWINDOW,
                class.as_ptr(),
                class.as_ptr(),
                WS_POPUP | WS_VISIBLE,
                -32000,
                -32000,
                1,
                1,
                std::ptr::null_mut(),
                std::ptr::null_mut(),
                std::ptr::null_mut(),
                std::ptr::null(),
            )
        };
        assert!(!window.is_null());
        let asked = || {
            // SAFETY: a live out-parameter and a window of this thread.
            unsafe {
                let mut msg: MSG = std::mem::zeroed();
                PeekMessageW(&mut msg, window, WM_CLOSE, WM_CLOSE, PM_REMOVE) != 0
            }
        };
        let seen = Windows::windows().unwrap().contains(&me);
        Windows::ask_close(me, born.started + 1).unwrap();
        let another = asked();
        Windows::ask_close(me, born.started).unwrap();
        let own = asked();
        // SAFETY: made above, by this thread.
        unsafe { DestroyWindow(window) };
        assert!(seen, "listed with its process");
        assert!(!another, "asked with a start that is not its own");
        assert!(own, "asked to close");
    }

    #[test]
    fn reg_query_answers_the_guid() {
        let out = "\r\n    MachineGuid    REG_SZ    1f2e-33\r\n";
        assert_eq!(reg_value(out, "MachineGuid").as_deref(), Some("1f2e-33"));
        assert_eq!(reg_value("nothing", "MachineGuid"), None);
    }

    #[test]
    fn extensionless_comes_last_and_a_cmd_goes_through_cmd() {
        assert_eq!(
            Windows::exe_extensions().last().map(String::as_str),
            Some("")
        );
        let (prog, args) = Windows::launch_prefix(Path::new("a.cmd"), &|| unreachable!());
        assert_eq!(prog, "cmd.exe");
        assert_eq!(args[..2], ["/c".to_owned(), "call".to_owned()]);
    }
}

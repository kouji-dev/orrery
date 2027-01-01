//! Linux, and any other Unix that is not macOS: systemd, `/bin/sh`, the static
//! musl builds, a 108-byte socket path.

use std::path::{Path, PathBuf};

use crate::{Desktop, Env, Paths, Service, Shell, Target};

/// Linux.
#[derive(Debug)]
pub struct Linux;

/// What an extension's process may inherit on any Unix.
pub(crate) const UNIX_GUEST_VARS: &[&str] = &[
    "PATH", "HOME", "TMPDIR", "USER", "LANG", "LC_ALL", "LC_CTYPE", "TZ",
];

impl Target for Linux {
    const NAME: &'static str = "linux";
    const IS_LINUX: bool = true;
    fn triple(arch: &str) -> String {
        format!("{arch}-unknown-linux-musl")
    }
}

impl Paths for Linux {
    const CASE_INSENSITIVE: bool = false;
    fn managed_config() -> PathBuf {
        PathBuf::from("/etc/orrery/managed.toml")
    }
}

impl Env for Linux {
    const GUEST_VARS: &'static [&'static str] = UNIX_GUEST_VARS;
}

impl Shell for Linux {
    const LINE: (&'static str, &'static str) = ("/bin/sh", "-c");
    const LINE_DESCRIPTION: &'static str = "One /bin/sh command line, passed as written.";
    fn tool_note() -> String {
        "This machine is linux and the command runs in /bin/sh (`sh -c`).".to_owned()
    }
}

impl Service for Linux {
    fn file(home: &Path, xdg_config: Option<&Path>, name: &str) -> Option<PathBuf> {
        let config = xdg_config.map_or_else(|| home.join(".config"), Path::to_path_buf);
        Some(config.join(format!("systemd/user/{name}.service")))
    }

    fn definition(exe: &Path, args: &[String], _path: Option<&str>) -> String {
        let quote = |s: &str| format!("\"{}\"", s.replace('\\', "\\\\").replace('"', "\\\""));
        let exec: Vec<String> = std::iter::once(exe.display().to_string())
            .chain(args.iter().cloned())
            .map(|a| quote(&a))
            .collect();
        format!(
            "[Unit]\nDescription=Orrery node: this machine's sessions\nAfter=network-online.target\n\n[Service]\nType=simple\nExecStart={}\nRestart=on-failure\nRestartSec=3\n\n[Install]\nWantedBy=default.target\n",
            exec.join(" ")
        )
    }

    fn register(_file: &Path, name: &str) -> Vec<(String, Vec<String>, bool)> {
        vec![
            systemctl(&["--user", "daemon-reload"]),
            systemctl(&["--user", "enable", &format!("{name}.service")]),
        ]
    }

    fn unregister(_file: &Path, name: &str) -> Vec<(String, Vec<String>, bool)> {
        vec![systemctl(&[
            "--user",
            "disable",
            &format!("{name}.service"),
        ])]
    }

    fn label(file: &Path) -> String {
        format!("systemd user unit {}", file.display())
    }
}

fn systemctl(args: &[&str]) -> (String, Vec<String>, bool) {
    (
        "systemctl".to_owned(),
        args.iter().map(|a| (*a).to_owned()).collect(),
        true,
    )
}

impl Desktop for Linux {
    const OPENER: &'static str = "xdg-open";
    fn machine_id() -> Option<String> {
        ["/etc/machine-id", "/var/lib/dbus/machine-id"]
            .iter()
            .find_map(|f| std::fs::read_to_string(f).ok())
    }
    /// `zenity`, GNOME's dialog program; a trailing `/` makes `--filename` a folder to start in.
    fn pick_command(
        folders: bool,
        title: &str,
        start: Option<&std::path::Path>,
    ) -> Option<(String, Vec<String>)> {
        let mut args = vec![
            "--file-selection".to_owned(),
            "--title".to_owned(),
            title.to_owned(),
        ];
        if folders {
            args.push("--directory".to_owned());
        }
        if let Some(start) = start {
            args.extend([
                "--filename".to_owned(),
                format!("{}/", start.to_string_lossy().trim_end_matches('/')),
            ]);
        }
        Some(("zenity".to_owned(), args))
    }
    const PICK_MISSING: &'static str = "install zenity, or type the path";
}

/// `/proc/<pid>/stat`: the parent (field 4) and the start (field 22). `None` for a zombie, which runs no more, and for a
/// line that is not one.
#[cfg(any(all(unix, not(target_os = "macos")), test))]
fn stat_born(stat: &str) -> Option<crate::Born> {
    // The name is between parentheses and may hold some, and spaces: read after the last.
    let mut fields = stat.rsplit_once(')')?.1.split_whitespace();
    if matches!(fields.next()?, "Z" | "X" | "x") {
        return None;
    }
    Some(crate::Born {
        parent: fields.next()?.parse().ok()?,
        started: fields.nth(17)?.parse().ok()?,
    })
}

#[cfg(all(unix, not(target_os = "macos")))]
mod here {
    use std::io;

    use super::Linux;
    use crate::{
        Channels, Files, Hold, Lead, Limits, PrivateChannel, Processes, Stats, Terminal, unix,
    };

    /// `sizeof(sockaddr_un.sun_path)`.
    const SOCKET_PATH_MAX: usize = 108;

    impl Processes for Linux {
        const ENFORCES_MEMORY: bool = true;
        const ORPHANS_ARE_ADOPTED: bool = true;
        fn login_path() -> Option<std::ffi::OsString> {
            unix::login_path()
        }
        fn isolate(cmd: &mut std::process::Command, lead: Lead, limits: Limits) {
            unix::isolate(cmd, lead, limits);
        }
        fn hold(_limits: Limits) -> io::Result<Hold> {
            Ok(Hold)
        }
        fn detach(cmd: &mut std::process::Command, _breakaway: bool) {
            unix::detach(cmd);
        }
        fn born(pid: u32) -> io::Result<Option<crate::Born>> {
            match std::fs::read(format!("/proc/{pid}/stat")) {
                Ok(stat) => Ok(super::stat_born(&String::from_utf8_lossy(&stat))),
                // It ended before the file was opened, or while it was read.
                Err(e)
                    if e.kind() == io::ErrorKind::NotFound
                        || e.raw_os_error() == Some(libc::ESRCH) =>
                {
                    Ok(None)
                }
                Err(e) => Err(e),
            }
        }
        /// The start counts from the boot, so the boot is named too.
        fn birth_mark(pid: u32) -> io::Result<Option<String>> {
            let Some(born) = Self::born(pid)? else {
                return Ok(None);
            };
            let boot = std::fs::read_to_string("/proc/sys/kernel/random/boot_id")?;
            Ok(Some(format!("{}:{}", boot.trim_end(), born.started)))
        }
        fn end_process(pid: u32, started: u64, now: bool) -> io::Result<()> {
            unix::end_process::<Self>(pid, started, now)
        }
        fn is_root() -> bool {
            // SAFETY: `geteuid` takes nothing and cannot fail.
            unsafe { libc::geteuid() == 0 }
        }
        fn chown_session(path: &std::path::Path) {
            let _ = std::os::unix::fs::chown(path, Some(1000), Some(1000));
        }
    }

    impl Files for Linux {
        fn restrict(path: &std::path::Path) -> io::Result<()> {
            unix::restrict(path)
        }
        fn create_private(path: &std::path::Path, text: &str) -> io::Result<()> {
            unix::create_private(path, text)
        }
        fn create_private_dir(path: &std::path::Path) -> io::Result<()> {
            unix::create_private_dir(path)
        }
        fn set_executable(path: &std::path::Path) -> io::Result<()> {
            unix::set_executable(path)
        }
        fn is_executable(path: &std::path::Path) -> bool {
            unix::is_executable(path)
        }
        fn symlink_dir(target: &std::path::Path, link: &std::path::Path) -> io::Result<()> {
            std::os::unix::fs::symlink(target, link)
        }
        fn remove_symlink(path: &std::path::Path) -> io::Result<()> {
            std::fs::remove_file(path)
        }
        fn link_or_note(target: &std::path::Path, link: &std::path::Path) -> io::Result<()> {
            std::os::unix::fs::symlink(target, link)
        }
        fn no_follow(options: &mut std::fs::OpenOptions) {
            unix::no_follow(options);
        }
        fn same_file(a: &std::fs::Metadata, b: &std::fs::Metadata) -> bool {
            unix::same_file(a, b)
        }
    }

    impl Stats for Linux {
        /// The proportional set: each shared page split between the processes
        /// that map it. `None` where the kernel has no `smaps_rollup`.
        fn private_bytes(pid: u32) -> Option<u64> {
            let text = std::fs::read_to_string(format!("/proc/{pid}/smaps_rollup")).ok()?;
            let line = text.lines().find(|l| l.starts_with("Pss:"))?;
            let kb: u64 = line.split_whitespace().nth(1)?.parse().ok()?;
            Some(kb * 1024)
        }
    }

    impl Channels for Linux {
        fn private(unique: &str, file: &str) -> io::Result<PrivateChannel> {
            unix::private_channel(unique, file, SOCKET_PATH_MAX)
        }
        fn name(name: &str) -> io::Result<interprocess::local_socket::Name<'_>> {
            unix::channel_name(name)
        }
        fn shared_name(
            name: &str,
            listening: bool,
        ) -> io::Result<interprocess::local_socket::Name<'static>> {
            unix::shared_name(name, listening)
        }
    }

    impl Terminal for Linux {
        const TRUECOLOR_DEFAULT: bool = false;
        const CLIENT_SHARES_GROUP: bool = true;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn linux_gets_the_static_build_and_a_user_unit() {
        assert_eq!(Linux::triple("x86_64"), "x86_64-unknown-linux-musl");
        let file = Linux::file(Path::new("/h"), None, "orrery-node").unwrap();
        assert!(file.ends_with(".config/systemd/user/orrery-node.service"));
        let xdg = Linux::file(Path::new("/h"), Some(Path::new("/x")), "n").unwrap();
        assert!(xdg.starts_with("/x"));
    }

    #[test]
    fn a_stat_line_says_the_parent_and_the_start_and_a_zombie_is_gone() {
        let line = |state: &str| {
            format!(
                "812 (a) (b c) {state} 400 812 812 0 -1 4194560 1 0 0 0 5 2 0 0 20 0 1 0 99123 1 2 3"
            )
        };
        assert_eq!(
            stat_born(&line("S")),
            Some(crate::Born {
                parent: 400,
                started: 99123
            })
        );
        assert_eq!(stat_born(&line("Z")), None);
        assert_eq!(stat_born("812 (a"), None);
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn the_mark_names_the_boot() {
        use crate::Processes as _;
        let me = std::process::id();
        let boot = std::fs::read_to_string("/proc/sys/kernel/random/boot_id").unwrap();
        let born = Linux::born(me).unwrap().expect("it runs");
        assert_eq!(
            Linux::birth_mark(me).unwrap(),
            Some(format!("{}:{}", boot.trim_end(), born.started))
        );
    }

    #[test]
    fn the_unit_quotes_every_argument() {
        let text = Linux::definition(Path::new("/o r/orrery"), &["node".into()], None);
        assert!(text.contains("ExecStart=\"/o r/orrery\" \"node\""));
    }
}

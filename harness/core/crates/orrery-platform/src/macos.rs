//! macOS: Apple silicon only, launchd, `/bin/sh`, a 104-byte socket path.

use std::path::{Path, PathBuf};

use crate::{Desktop, Env, Paths, Service, Shell, Target};

/// macOS.
#[derive(Debug)]
pub struct MacOs;

const LAUNCHD_LABEL: &str = "dev.orrery.node";

impl Target for MacOs {
    const NAME: &'static str = "macos";
    fn triple(arch: &str) -> String {
        format!("{arch}-apple-darwin")
    }
}

impl Paths for MacOs {
    const CASE_INSENSITIVE: bool = true;
    fn managed_config() -> PathBuf {
        PathBuf::from("/Library/Application Support/Orrery/managed.toml")
    }
}

impl Env for MacOs {
    const GUEST_VARS: &'static [&'static str] = crate::linux::UNIX_GUEST_VARS;
}

impl Shell for MacOs {
    const LINE: (&'static str, &'static str) = ("/bin/sh", "-c");
    const LINE_DESCRIPTION: &'static str = "One /bin/sh command line, passed as written.";
    fn tool_note() -> String {
        "This machine is macos and the command runs in /bin/sh (`sh -c`).".to_owned()
    }
    fn in_new_window(line: &str) -> (String, Vec<String>) {
        let script = line.replace('\\', "\\\\").replace('"', "\\\"");
        (
            "osascript".to_owned(),
            vec![
                "-e".to_owned(),
                format!("tell application \"Terminal\" to do script \"{script}\""),
                "-e".to_owned(),
                "tell application \"Terminal\" to activate".to_owned(),
            ],
        )
    }
}

impl Service for MacOs {
    fn file(home: &Path, _xdg_config: Option<&Path>, _name: &str) -> Option<PathBuf> {
        Some(home.join(format!("Library/LaunchAgents/{LAUNCHD_LABEL}.plist")))
    }

    fn definition(exe: &Path, args: &[String], path: Option<&str>) -> String {
        let escape = |s: &str| {
            s.replace('&', "&amp;")
                .replace('<', "&lt;")
                .replace('>', "&gt;")
        };
        let program: String = std::iter::once(exe.display().to_string())
            .chain(args.iter().cloned())
            .map(|a| format!("    <string>{}</string>\n", escape(&a)))
            .collect();
        // launchd starts it with a bare PATH, which finds no Homebrew tool.
        let env = path.map_or_else(String::new, |p| {
            format!(
                "  <key>EnvironmentVariables</key>\n  <dict>\n    <key>PATH</key>\n    <string>{}</string>\n  </dict>\n",
                escape(p)
            )
        });
        format!(
            "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<!DOCTYPE plist PUBLIC \"-//Apple//DTD PLIST 1.0//EN\" \"http://www.apple.com/DTDs/PropertyList-1.0.dtd\">\n<plist version=\"1.0\">\n<dict>\n  <key>Label</key>\n  <string>{LAUNCHD_LABEL}</string>\n  <key>ProgramArguments</key>\n  <array>\n{program}  </array>\n{env}  <key>RunAtLoad</key>\n  <true/>\n  <key>KeepAlive</key>\n  <dict>\n    <key>SuccessfulExit</key>\n    <false/>\n  </dict>\n</dict>\n</plist>\n"
        )
    }

    fn register(file: &Path, _name: &str) -> Vec<(String, Vec<String>, bool)> {
        let domain = gui_domain();
        let file = file.display().to_string();
        vec![
            // Already registered is what a re-install looks like: not a failure.
            launchctl(&["bootout", &domain, &file], false),
            launchctl(&["bootstrap", &domain, &file], true),
        ]
    }

    fn unregister(file: &Path, _name: &str) -> Vec<(String, Vec<String>, bool)> {
        vec![launchctl(
            &["bootout", &gui_domain(), &file.display().to_string()],
            true,
        )]
    }

    fn label(file: &Path) -> String {
        format!("launchd agent {}", file.display())
    }
}

fn launchctl(args: &[&str], must: bool) -> (String, Vec<String>, bool) {
    (
        "launchctl".to_owned(),
        args.iter().map(|a| (*a).to_owned()).collect(),
        must,
    )
}

/// `gui/<uid>`: the logged-in person's launchd domain.
fn gui_domain() -> String {
    #[cfg(unix)]
    // SAFETY: `getuid` takes nothing and cannot fail.
    let uid = unsafe { libc::getuid() };
    #[cfg(not(unix))]
    let uid = 501;
    format!("gui/{uid}")
}

/// `"IOPlatformUUID" = "<id>"` from `ioreg`.
fn ioreg_uuid(out: &str) -> Option<String> {
    let line = out.lines().find(|l| l.contains("\"IOPlatformUUID\""))?;
    let value = line.split('=').nth(1)?.trim().trim_matches('"');
    Some(value.to_owned())
}

impl Desktop for MacOs {
    const OPENER: &'static str = "open";
    fn machine_id() -> Option<String> {
        let out = std::process::Command::new("ioreg")
            .args(["-rd1", "-c", "IOPlatformExpertDevice"])
            .output()
            .ok()?;
        ioreg_uuid(&String::from_utf8_lossy(&out.stdout))
    }
    /// AppleScript's own dialog, brought in front. The title and the folder are the script's arguments.
    fn pick_command(
        folders: bool,
        title: &str,
        start: Option<&std::path::Path>,
    ) -> Option<(String, Vec<String>)> {
        let choose = if folders {
            "choose folder"
        } else {
            "choose file"
        };
        let script = format!(
            "on run argv\n\
             activate\n\
             if (item 2 of argv) is \"\" then\n\
             return POSIX path of ({choose} with prompt (item 1 of argv))\n\
             end if\n\
             return POSIX path of ({choose} with prompt (item 1 of argv) default location (POSIX file (item 2 of argv)))\n\
             end run"
        );
        let start = start
            .map(|s| s.to_string_lossy().into_owned())
            .unwrap_or_default();
        Some((
            "osascript".to_owned(),
            vec!["-e".to_owned(), script, title.to_owned(), start],
        ))
    }
    const PICK_CANCELLED: &'static str = "-128";
}

#[cfg(target_os = "macos")]
mod here {
    use std::io;

    use super::MacOs;
    use crate::{
        Channels, Files, Hold, Lead, Limits, PrivateChannel, Processes, Stats, Terminal, unix,
    };

    /// `sizeof(sockaddr_un.sun_path)`.
    const SOCKET_PATH_MAX: usize = 104;

    impl Processes for MacOs {
        // `RLIMIT_AS` on macOS does not bound resident memory the way it does on
        // Linux, so a ceiling there is sampling, not enforcement.
        const ENFORCES_MEMORY: bool = false;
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
        #[allow(unsafe_code, reason = "there is no safe proc_pidinfo")]
        fn born(pid: u32) -> io::Result<Option<crate::Born>> {
            let Ok(pid) = i32::try_from(pid) else {
                return Ok(None);
            };
            // SAFETY: an all-zero struct of integers is a valid one.
            let mut info: libc::proc_bsdinfo = unsafe { std::mem::zeroed() };
            let size = std::mem::size_of::<libc::proc_bsdinfo>() as libc::c_int;
            // SAFETY: `info` is a live struct of the kind asked for, and `size` is its own.
            let got = unsafe {
                libc::proc_pidinfo(
                    pid,
                    libc::PROC_PIDTBSDINFO,
                    0,
                    std::ptr::from_mut(&mut info).cast(),
                    size,
                )
            };
            if got == size {
                return Ok((info.pbi_status != libc::SZOMB).then_some(crate::Born {
                    parent: info.pbi_ppid,
                    started: info.pbi_start_tvsec * 1_000_000 + info.pbi_start_tvusec,
                }));
            }
            let e = io::Error::last_os_error();
            if e.raw_os_error() == Some(libc::ESRCH) {
                Ok(None)
            } else {
                Err(e)
            }
        }
        fn end_process(pid: u32, started: u64, now: bool) -> io::Result<()> {
            unix::end_process::<Self>(pid, started, now)
        }
    }

    impl Files for MacOs {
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

    impl Stats for MacOs {
        /// The physical footprint: what Activity Monitor calls Memory.
        #[allow(unsafe_code, reason = "there is no safe proc_pid_rusage")]
        fn private_bytes(pid: u32) -> Option<u64> {
            let mut info: libc::rusage_info_v4 = unsafe { std::mem::zeroed() };
            // SAFETY: `info` is a live struct of the version asked for, and the
            // call only writes into it. It answers nonzero for a process gone.
            let ok = unsafe {
                libc::proc_pid_rusage(
                    i32::try_from(pid).ok()?,
                    libc::RUSAGE_INFO_V4,
                    std::ptr::from_mut(&mut info).cast(),
                )
            };
            (ok == 0).then_some(info.ri_phys_footprint)
        }
    }

    impl Channels for MacOs {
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

    impl Terminal for MacOs {
        const TRUECOLOR_DEFAULT: bool = false;
        const CLIENT_SHARES_GROUP: bool = true;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_m5_gets_the_apple_silicon_build() {
        assert_eq!(MacOs::triple("aarch64"), "aarch64-apple-darwin");
    }

    #[test]
    fn the_plist_is_escaped_and_carries_the_search_path() {
        let text = MacOs::definition(
            Path::new("/opt/o&o/orrery"),
            &["node".into(), "run".into()],
            Some("/opt/homebrew/bin:/usr/bin"),
        );
        assert!(text.contains("<string>/opt/o&amp;o/orrery</string>"));
        assert!(text.contains("<string>node</string>\n    <string>run</string>"));
        assert!(text.contains("<key>PATH</key>\n    <string>/opt/homebrew/bin:/usr/bin</string>"));
        assert!(!MacOs::definition(Path::new("/o"), &[], None).contains("PATH"));
    }

    #[test]
    fn registering_clears_an_old_copy_without_failing_on_it() {
        let cmds = MacOs::register(Path::new("/h/a.plist"), "x");
        assert_eq!(cmds[0].1[0], "bootout");
        assert!(!cmds[0].2);
        assert_eq!(cmds[1].1[0], "bootstrap");
        assert!(cmds[1].2);
        assert!(cmds[1].1[1].starts_with("gui/"));
    }

    #[test]
    fn the_agent_lives_in_launch_agents() {
        let file = MacOs::file(Path::new("/Users/a"), None, "orrery-node").unwrap();
        assert!(file.ends_with("Library/LaunchAgents/dev.orrery.node.plist"));
    }

    #[test]
    fn ioreg_answers_the_uuid() {
        let out = "  | \"IOPlatformUUID\" = \"AB-CD\"\n";
        assert_eq!(ioreg_uuid(out).as_deref(), Some("AB-CD"));
        assert_eq!(ioreg_uuid("nothing"), None);
    }
}

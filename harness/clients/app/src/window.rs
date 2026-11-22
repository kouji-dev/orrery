//! `orrery --ade --window` (decision 0141 §1): the same shell in a native
//! window, on each desktop's own backend.
//!
//! shortcut: the window runs the shell alone; extensions' views are composed
//! only in the terminal for now (plan 53 F4 brings the window to parity).

use crate::host::Core;

#[cfg(windows)]
pub fn run(core: &Core) -> std::process::ExitCode {
    use nsh_platform_windows::{AppOptions, AppSource, Limits, run_app};
    let options = AppOptions {
        title: "Orrery".to_owned(),
        host: core.shell.clone(),
        limits: Limits::standalone(),
        ..AppOptions::default()
    };
    run_app(AppSource::Bundle(crate::bundles::shell()), options)
}

#[cfg(target_os = "macos")]
pub fn run(core: &Core) -> std::process::ExitCode {
    use nsh_platform_macos::{AppOptions, AppSource, Limits, run_app};
    let options = AppOptions {
        host: core.shell.clone(),
        limits: Limits::standalone(),
        ..AppOptions::default()
    };
    run_app(AppSource::Bundle(crate::bundles::shell()), options)
}

#[cfg(target_os = "linux")]
pub fn run(core: &Core) -> std::process::ExitCode {
    use nsh_platform_linux::{AppOptions, AppSource, Limits, run_app};
    let options = AppOptions {
        host: core.shell.clone(),
        limits: Limits::standalone(),
        ..AppOptions::default()
    };
    let _ = run_app(AppSource::Bundle(crate::bundles::shell()), options);
    std::process::ExitCode::SUCCESS
}

#[cfg(not(any(windows, target_os = "macos", target_os = "linux")))]
pub fn run(_core: &Core) -> std::process::ExitCode {
    eprintln!("orrery-app: no window on this system; run `orrery --ade` without --window");
    std::process::ExitCode::FAILURE
}

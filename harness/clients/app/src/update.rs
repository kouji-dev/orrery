//! How the app updates (decision 0152 §4): with `orrery`, by the installer
//! that put both there. No updater of its own: the tray runs the installer,
//! in a console the person sees, then offers a restart.

use std::path::{Path, PathBuf};

/// The Windows installer, as the install page gives it.
pub const INSTALLER: &str = "https://getorrery.dev/install.ps1";

/// The folder the installer put this app in, when it did: `~/.orrery/bin`.
/// Anywhere else (a build, a custom `ORRERY_INSTALL_DIR`) the tray does not
/// offer an update, so a run never overwrites a build or another install.
pub fn installed_dir(exe: &Path, profile: Option<&Path>) -> Option<PathBuf> {
    let dir = exe.parent()?;
    let default = profile?.join(".orrery").join("bin");
    same(dir, &default).then(|| dir.to_path_buf())
}

fn same(a: &Path, b: &Path) -> bool {
    let norm = |p: &Path| {
        p.to_string_lossy()
            .replace('\\', "/")
            .trim_end_matches('/')
            .to_lowercase()
    };
    norm(a) == norm(b)
}

/// Runs the installer into `dir`, in a console of its own; it exits 0 once
/// installed, else waits for Enter after saying why.
#[cfg(windows)]
pub fn start(dir: &Path) -> std::io::Result<std::process::Child> {
    use std::os::windows::process::CommandExt as _;
    const CREATE_NEW_CONSOLE: u32 = 0x10;
    let script = format!(
        "try {{ irm {INSTALLER} | iex; exit 0 }} catch {{ Write-Host $_; Read-Host 'The update failed. Press Enter to close'; exit 1 }}"
    );
    std::process::Command::new("powershell.exe")
        .args([
            "-NoProfile",
            "-ExecutionPolicy",
            "Bypass",
            "-Command",
            &script,
        ])
        .env("ORRERY_INSTALL_DIR", dir)
        // The PATH entry is there from the first install.
        .env("ORRERY_NO_PATH", "1")
        .creation_flags(CREATE_NEW_CONSOLE)
        .spawn()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_the_installers_folder_is_updated() {
        let home = Path::new("C:/Users/me");
        let installed = Path::new("C:\\Users\\me\\.orrery\\bin\\orrery-app.exe");
        assert_eq!(
            installed_dir(installed, Some(home)).as_deref(),
            Some(Path::new("C:\\Users\\me\\.orrery\\bin"))
        );
        let build = Path::new("C:/code/target/debug/orrery-app.exe");
        assert_eq!(installed_dir(build, Some(home)), None);
        assert_eq!(installed_dir(installed, None), None);
    }
}

//! The build id (`orrery_transport::BUILD`, decision 0180): `ORRERY_BUILD` when
//! the release sets it, else the commit (`-dirty` with uncommitted changes),
//! else `unknown`.

use std::process::Command;

fn git(args: &[&str]) -> Option<String> {
    let out = Command::new("git")
        .args(args)
        .current_dir(std::env::var_os("CARGO_MANIFEST_DIR")?)
        .output()
        .ok()?;
    out.status
        .success()
        .then(|| String::from_utf8_lossy(&out.stdout).trim().to_owned())
}

fn main() {
    println!("cargo:rerun-if-env-changed=ORRERY_BUILD");
    let build = match std::env::var("ORRERY_BUILD") {
        Ok(set) if !set.trim().is_empty() => set.trim().to_owned(),
        _ => {
            // A worktree's HEAD is in its own git dir, its branch in the common one: `--git-path` finds both.
            for path in ["HEAD", "packed-refs"] {
                if let Some(file) =
                    git(&["rev-parse", "--path-format=absolute", "--git-path", path])
                {
                    println!("cargo:rerun-if-changed={file}");
                }
            }
            if let Some(branch) = git(&["symbolic-ref", "-q", "HEAD"])
                && let Some(file) =
                    git(&["rev-parse", "--path-format=absolute", "--git-path", &branch])
            {
                println!("cargo:rerun-if-changed={file}");
            }
            match git(&["rev-parse", "--short=12", "HEAD"]) {
                Some(commit) if !commit.is_empty() => {
                    // shortcut: `-dirty` is read when the build script runs (a commit or ORRERY_BUILD), not on every edit.
                    let dirty = git(&["status", "--porcelain", "--untracked-files=no"])
                        .is_some_and(|s| !s.is_empty());
                    if dirty {
                        format!("{commit}-dirty")
                    } else {
                        commit
                    }
                }
                _ => "unknown".to_owned(),
            }
        }
    };
    println!("cargo:rustc-env=ORRERY_BUILD={build}");
}

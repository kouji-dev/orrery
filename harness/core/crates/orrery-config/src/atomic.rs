//! Writes shared by many processes: whole or not at all, and one at a time.
//!
//! `trust.toml`, `config.toml`, the journal and the node's session lists are
//! read and written by every `orrery` running. A plain `fs::write` cut off by
//! a crash leaves half a file, and two processes sharing one temp name
//! overwrite each other's half.

use std::io;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

/// A temp name beside `path` no other write uses, of this process or another.
fn temp_beside(path: &Path) -> PathBuf {
    static NEXT: AtomicU64 = AtomicU64::new(0);
    let mut tmp = path.as_os_str().to_owned();
    tmp.push(format!(
        ".tmp-{}-{}",
        std::process::id(),
        NEXT.fetch_add(1, Ordering::Relaxed)
    ));
    PathBuf::from(tmp)
}

/// Write `bytes` to `path` through a temp file of this process's own, then
/// rename it into place: a reader sees the old file or the new one.
///
/// A symlink is followed and the file it points at replaced, so a config
/// kept in a dotfiles repository stays linked. The file keeps its
/// permissions: a `chmod 600` file holding a key does not come back `644`.
///
/// # Errors
///
/// When the folder cannot be made, or the write or the rename fails.
pub fn write(path: &Path, bytes: impl AsRef<[u8]>) -> io::Result<()> {
    let target = std::fs::canonicalize(path).unwrap_or_else(|_| path.to_path_buf());
    let path = target.as_path();
    let kept = std::fs::metadata(path).ok().map(|m| m.permissions());
    if let Some(parent) = path.parent()
        && !parent.as_os_str().is_empty()
    {
        std::fs::create_dir_all(parent)?;
    }
    let tmp = temp_beside(path);
    let staged = std::fs::write(&tmp, bytes).and_then(|()| match kept {
        Some(perms) => std::fs::set_permissions(&tmp, perms),
        None => Ok(()),
    });
    if let Err(e) = staged.and_then(|()| std::fs::rename(&tmp, path)) {
        let _ = std::fs::remove_file(&tmp);
        return Err(e);
    }
    Ok(())
}

/// [`write`] for a copy that must outlive a power loss and holds what a file for its owner alone may hold: synced
/// before the rename, and made for its owner alone. Slower than [`write`] (a sync can take 50 ms): never on a window's thread.
///
/// # Errors
///
/// When the write, the sync or the rename fails.
pub fn write_private(path: &Path, bytes: impl AsRef<[u8]>) -> io::Result<()> {
    let tmp = temp_beside(path);
    let done = create_private(&tmp, bytes).and_then(|()| std::fs::rename(&tmp, path));
    if done.is_err() {
        let _ = std::fs::remove_file(&tmp);
    }
    done
}

/// Make `path` with `bytes`, synced, for its owner alone; refused when it is there already.
///
/// # Errors
///
/// When it exists, or cannot be written.
pub fn create_private(path: &Path, bytes: impl AsRef<[u8]>) -> io::Result<()> {
    use std::io::Write;
    // Empty first: it is its owner's alone before anything is in it.
    <orrery_platform::Os as orrery_platform::Files>::create_private(path, "")?;
    let mut f = std::fs::OpenOptions::new().write(true).open(path)?;
    f.write_all(bytes.as_ref())?;
    f.sync_all()
}

/// Run `f` holding `<path>.lock` against every other process, so a read,
/// change and write of `path` is not lost to another one in between.
///
/// # Errors
///
/// When the lock file cannot be opened or locked.
pub fn locked<T>(path: &Path, f: impl FnOnce() -> T) -> io::Result<T> {
    if let Some(parent) = path.parent()
        && !parent.as_os_str().is_empty()
    {
        std::fs::create_dir_all(parent)?;
    }
    let mut lock_path = path.as_os_str().to_owned();
    lock_path.push(".lock");
    let file = std::fs::OpenOptions::new()
        .create(true)
        .truncate(false)
        .write(true)
        .open(PathBuf::from(lock_path))?;
    let mut lock = fd_lock::RwLock::new(file);
    let _held = lock.write()?;
    Ok(f())
}

#[cfg(test)]
mod tests {
    #[cfg(unix)]
    #[test]
    fn a_link_stays_a_link_and_the_mode_is_kept() {
        use std::os::unix::fs::PermissionsExt;
        let dir = tempfile::tempdir().unwrap();
        let real = dir.path().join("dotfiles-config.toml");
        std::fs::write(&real, "a = 1").unwrap();
        std::fs::set_permissions(&real, std::fs::Permissions::from_mode(0o600)).unwrap();
        let link = dir.path().join("config.toml");
        std::os::unix::fs::symlink(&real, &link).unwrap();
        super::write(&link, "a = 2").unwrap();
        assert!(
            std::fs::symlink_metadata(&link)
                .unwrap()
                .file_type()
                .is_symlink()
        );
        assert_eq!(std::fs::read_to_string(&real).unwrap(), "a = 2");
        assert_eq!(
            std::fs::metadata(&real).unwrap().permissions().mode() & 0o777,
            0o600
        );
    }

    #[test]
    fn a_second_write_replaces_the_first() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("x.toml");
        super::write(&path, "one").unwrap();
        super::write(&path, "two").unwrap();
        assert_eq!(std::fs::read_to_string(&path).unwrap(), "two");
    }

    #[test]
    fn writers_in_parallel_leave_one_whole_file() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("list.json");
        let threads: Vec<_> = (0..8)
            .map(|n| {
                let path = path.clone();
                std::thread::spawn(move || {
                    for _ in 0..20 {
                        super::locked(&path, || super::write(&path, format!("{n}").repeat(1000)))
                            .unwrap()
                            .unwrap();
                    }
                })
            })
            .collect();
        for t in threads {
            t.join().unwrap();
        }
        let text = std::fs::read_to_string(&path).unwrap();
        assert_eq!(text.len(), 1000);
        assert!(text.chars().all(|c| c == text.chars().next().unwrap()));
        let left: Vec<_> = std::fs::read_dir(dir.path())
            .unwrap()
            .filter_map(Result::ok)
            .filter(|e| e.file_name().to_string_lossy().contains(".tmp-"))
            .collect();
        assert!(left.is_empty(), "no temp file is left behind");
    }
}

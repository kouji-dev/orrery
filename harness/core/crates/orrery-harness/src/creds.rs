//! Where a login puts the token, so the next process finds it.
//!
//! # Why this exists at all
//!
//! `orrery auth login` had nowhere to write. The two stores a provider could be
//! given were [`MemoryCredStore`](orrery_ext_api::creds::MemoryCredStore),
//! which dies with the process, and
//! [`EnvCredStore`](orrery_ext_api::creds::EnvCredStore), which refuses to
//! write on purpose — "a login that wrote to the process environment would be
//! lost at exit and invisible to every other process, which is worse than
//! refusing". So the only working path to a real model was an undocumented
//! `ANTHROPIC_API_KEY`, and the whole device-code flow had no destination.
//!
//! # It is the `creds` grant, not a file the user manages
//!
//! The file is the **broker's**, under the state directory, in exactly the
//! format [`orrery_broker::FileCredStore`] reads and writes — one
//! `name=value` per line, permissions restricted where the platform has them.
//! A person does not edit it and nothing documents its shape as configuration;
//! `/providers`, `orrery providers` and the provider are its only
//! readers and writers. When the broker grows an outgoing transport of its own
//! (plan 14), [`CredStore::get`] here is the one method that goes, and nothing
//! above it changes — which is the same seam
//! [`LayeredCredStore`](orrery_ext_api::creds::LayeredCredStore) documents.
//!
//! # What `get` costs, and why it is here anyway
//!
//! The broker's own `CredStore` has `apply`, `store` and `has` and
//! deliberately no `get`: it *uses* a credential and never returns one. That
//! only works while the broker owns the socket, and it does not yet — a
//! provider still builds its own request and therefore has to have the key.
//! This type is the honest version of that gap: one `get`, one call site, and
//! a `Debug` that prints names and never values.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use async_trait::async_trait;
use orrery_ext_api::creds::CredStore;
use orrery_ext_api::{BrokerError, BrokerResult};
use orrery_platform::{Files, Os};
use parking_lot::Mutex;

/// The file, under the state directory.
const FILE: &str = "credentials";

/// Credentials in the state directory, one grant per line.
pub struct FileGrants {
    path: PathBuf,
    lock: Mutex<()>,
}

impl std::fmt::Debug for FileGrants {
    /// Names, never values.
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("FileGrants")
            .field("path", &self.path.display().to_string())
            .finish_non_exhaustive()
    }
}

impl FileGrants {
    /// The store for one state directory.
    ///
    /// Nothing is created until something is written: a binary that only ever
    /// *reads* a grant must not leave a credential file behind.
    #[must_use]
    pub fn in_state_dir(state_dir: &Path) -> Self {
        Self {
            path: state_dir.join(FILE),
            lock: Mutex::new(()),
        }
    }

    /// Where it is, so a message can name it.
    #[must_use]
    pub fn path(&self) -> &Path {
        &self.path
    }

    fn read(&self) -> BTreeMap<String, String> {
        let Ok(text) = std::fs::read_to_string(&self.path) else {
            return BTreeMap::new();
        };
        text.lines()
            .filter_map(|line| line.split_once('='))
            .map(|(k, v)| (k.trim().to_owned(), v.trim().to_owned()))
            .collect()
    }

    /// Change the held set under a lock **every process** honours, and
    /// replace the file in one step.
    ///
    /// # Why a lock file, and why a rename
    ///
    /// The in-process mutex only serialised one `FileGrants`. Two `orrery`
    /// processes — a `serve` renewing a token while `/providers` stores
    /// another — each read the file, each changed their copy, and the second
    /// write silently took back the first: a rotated refresh token lost that
    /// way is a sign-out nobody asked for. So every read-modify-write holds an
    /// exclusive lock on `credentials.lock`, beside the file.
    ///
    /// The write goes to a temporary file that is renamed over the real one,
    /// so a reader never sees half a file and a crash mid-write leaves the old
    /// one whole. Readers therefore need no lock at all, which keeps the rule
    /// that reading never creates anything.
    fn modify(
        &self,
        change: impl FnOnce(&mut BTreeMap<String, String>) -> bool,
    ) -> BrokerResult<()> {
        let _in_process = self.lock.lock();
        if let Some(parent) = self.path.parent()
            && !parent.as_os_str().is_empty()
        {
            std::fs::create_dir_all(parent).map_err(|e| io(&self.path, &e))?;
        }
        let lock_path = self.path.with_extension("lock");
        let lock_file = std::fs::OpenOptions::new()
            .create(true)
            .truncate(false)
            .write(true)
            .open(&lock_path)
            .map_err(|e| io(&lock_path, &e))?;
        let mut lock = fd_lock::RwLock::new(lock_file);
        let _across_processes = lock.write().map_err(|e| io(&lock_path, &e))?;

        // Read *under* the lock: what another process wrote a moment ago is
        // what this change applies to.
        let mut held = self.read();
        if !change(&mut held) {
            return Ok(());
        }
        let body: String = held
            .iter()
            .map(|(k, v)| {
                format!(
                    "{k}={v}
"
                )
            })
            .collect();
        let staged = self
            .path
            .with_extension(format!("tmp-{}", std::process::id()));
        std::fs::write(&staged, body).map_err(|e| io(&staged, &e))?;
        // Restricted before it is renamed into place, so there is no moment at
        // which the real path is readable by anybody else.
        if let Err(e) = restrict(&staged) {
            let _ = std::fs::remove_file(&staged);
            return Err(e);
        }
        std::fs::rename(&staged, &self.path).map_err(|e| {
            let _ = std::fs::remove_file(&staged);
            io(&self.path, &e)
        })
    }
}

#[async_trait]
impl CredStore for FileGrants {
    async fn get(&self, grant: &str) -> BrokerResult<Option<String>> {
        Ok(self.read().get(grant).cloned())
    }

    async fn put(&self, grant: &str, secret: &str) -> BrokerResult<()> {
        self.modify(|held| {
            held.insert(grant.to_owned(), secret.to_owned());
            true
        })
    }

    async fn clear(&self, grant: &str) -> BrokerResult<()> {
        // Clearing something that was never there is not a failure: `logout`
        // twice is `logout`. And it writes nothing, so a logout on a machine
        // that never signed in leaves no file behind.
        if !self.read().contains_key(grant) {
            return Ok(());
        }
        self.modify(|held| held.remove(grant).is_some())
    }

    async fn has(&self, grant: &str) -> BrokerResult<bool> {
        Ok(self.read().contains_key(grant))
    }
}

/// The user's credential file, with the per-workspace one behind it.
///
/// # Why the user directory
///
/// A login used to land under the state directory, which defaults to
/// `<workspace>/.orrery`, so signing in once meant signing in once **per
/// project**, and the interactive client's `/login` would have taught people
/// that a login does not stick. The file now lives beside the user layer,
/// `~/.orrery/credentials`, which applies in every workspace. It is still the
/// broker's file and not configuration: `config explain` never reads it.
///
/// The old per-workspace file is still **read**, so a login made before this
/// moved keeps working; it is never written again. `clear` empties both, so
/// `logout` means logged out wherever the token was.
///
/// It is read only in a workspace the person trusts: a repo can commit that
/// file, and its token would then sign their prompts on someone else's account.
pub struct UserGrants {
    user: Option<FileGrants>,
    legacy: FileGrants,
    /// Whether `legacy` may answer a read.
    read_legacy: bool,
}

impl std::fmt::Debug for UserGrants {
    /// Paths, never values.
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("UserGrants")
            .field(
                "user",
                &self.user.as_ref().map(|g| g.path().display().to_string()),
            )
            .field("legacy", &self.legacy.path().display().to_string())
            .finish()
    }
}

impl UserGrants {
    /// The user directory's file first, the state directory's behind it.
    ///
    /// With no user directory known there is only the state directory's, which
    /// is what every login did before.
    #[must_use]
    pub fn new(user_dir: Option<&Path>, state_dir: &Path) -> Self {
        let legacy = FileGrants::in_state_dir(state_dir);
        let user = user_dir
            .map(FileGrants::in_state_dir)
            // The same file twice — `orrery` run from the home directory — is
            // one file, read once.
            .filter(|user| user.path() != legacy.path());
        // With no user file, the state directory's is the only one there is.
        let read_legacy = match (&user, user_dir) {
            (Some(_), Some(dir)) => trusted(dir, state_dir),
            _ => true,
        };
        Self {
            user,
            legacy,
            read_legacy,
        }
    }

    /// For the real user directory, `~/.orrery`.
    #[must_use]
    pub fn for_state_dir(state_dir: &Path) -> Self {
        Self::new(orrery_config::layer::user_dir().as_deref(), state_dir)
    }

    /// Where a login is written, so a message can name it.
    #[must_use]
    pub fn path(&self) -> &Path {
        self.user
            .as_ref()
            .map_or(self.legacy.path(), FileGrants::path)
    }

    fn primary(&self) -> &FileGrants {
        self.user.as_ref().unwrap_or(&self.legacy)
    }
}

#[async_trait]
impl CredStore for UserGrants {
    async fn get(&self, grant: &str) -> BrokerResult<Option<String>> {
        if let Some(user) = &self.user
            && let Some(value) = user.get(grant).await?
        {
            return Ok(Some(value));
        }
        if !self.read_legacy {
            return Ok(None);
        }
        self.legacy.get(grant).await
    }

    async fn put(&self, grant: &str, secret: &str) -> BrokerResult<()> {
        self.primary().put(grant, secret).await
    }

    async fn clear(&self, grant: &str) -> BrokerResult<()> {
        if let Some(user) = &self.user {
            user.clear(grant).await?;
        }
        self.legacy.clear(grant).await
    }

    async fn has(&self, grant: &str) -> BrokerResult<bool> {
        if let Some(user) = &self.user
            && user.has(grant).await?
        {
            return Ok(true);
        }
        Ok(self.read_legacy && self.legacy.has(grant).await?)
    }
}

/// Whether the person stored a yes for the workspace `state_dir` belongs to
/// (`<workspace>/.orrery`, or the workspace itself).
fn trusted(user_dir: &Path, state_dir: &Path) -> bool {
    let Ok(store) = orrery_config::trust::TrustStore::open_outside_project(user_dir) else {
        return false;
    };
    std::iter::once(state_dir)
        .chain(state_dir.parent())
        .any(|dir| store.answer(dir) == Some(true))
}

/// The stored grants, with the shell's variables behind them: but a grant
/// with a sign-in (`<grant>.oauth`) is never answered from the shell. An
/// `ANTHROPIC_API_KEY` left in a shell would otherwise sign every request
/// ahead of the sign-in, billing that key with no word said (the documented
/// order is configured key, then sign-in, then variables).
pub struct ShellBehindSignIn {
    /// Logins and stored keys; every write lands here.
    pub stored: Arc<dyn CredStore>,
    /// The shell's variables, read only.
    pub shell: Arc<dyn CredStore>,
}

#[async_trait]
impl CredStore for ShellBehindSignIn {
    async fn get(&self, grant: &str) -> BrokerResult<Option<String>> {
        if let Some(value) = self.stored.get(grant).await? {
            return Ok(Some(value));
        }
        let signed_in = !grant.ends_with(orrery_oauth::GRANT_SUFFIX)
            && self
                .stored
                .has(&format!("{grant}{}", orrery_oauth::GRANT_SUFFIX))
                .await?;
        if signed_in {
            return Ok(None);
        }
        self.shell.get(grant).await
    }

    async fn put(&self, grant: &str, secret: &str) -> BrokerResult<()> {
        self.stored.put(grant, secret).await
    }

    async fn clear(&self, grant: &str) -> BrokerResult<()> {
        self.stored.clear(grant).await
    }
}

fn io(path: &Path, e: &std::io::Error) -> BrokerError {
    BrokerError::Io {
        message: format!("{}: {e}", path.display()),
    }
}

/// Owner-only where the OS has modes. Windows has none: the file keeps the user
/// profile's ACL, and a real keychain backend is what `CredStore` exists to allow.
fn restrict(path: &Path) -> BrokerResult<()> {
    Os::restrict(path).map_err(|e| io(path, &e))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn a_token_survives_the_process_that_wrote_it() {
        let dir = tempfile::tempdir().expect("a state dir");
        let store = FileGrants::in_state_dir(dir.path());
        assert!(!store.has("anthropic").await.expect("a read"));
        assert!(
            !store.path().exists(),
            "reading must not create a credential file"
        );

        store.put("anthropic", "tok-1").await.expect("a write");
        // A second store over the same directory is the next process.
        let next = FileGrants::in_state_dir(dir.path());
        assert_eq!(
            next.get("anthropic").await.expect("a read").as_deref(),
            Some("tok-1")
        );
        assert!(next.has("anthropic").await.expect("a read"));

        next.put("anthropic", "tok-2").await.expect("a rotation");
        assert_eq!(
            store.get("anthropic").await.expect("a read").as_deref(),
            Some("tok-2"),
            "rotation replaces the value under the name"
        );

        next.clear("anthropic").await.expect("a logout");
        assert!(!store.has("anthropic").await.expect("a read"));
        next.clear("anthropic")
            .await
            .expect("logging out twice is not an error");
    }

    #[tokio::test]
    async fn one_grant_does_not_disturb_another() {
        let dir = tempfile::tempdir().expect("a state dir");
        let store = FileGrants::in_state_dir(dir.path());
        store.put("anthropic", "access").await.expect("a write");
        store
            .put("anthropic.refresh", "refresh")
            .await
            .expect("a write");
        store.clear("anthropic").await.expect("a clear");
        assert_eq!(
            store
                .get("anthropic.refresh")
                .await
                .expect("a read")
                .as_deref(),
            Some("refresh")
        );
    }

    #[tokio::test]
    async fn a_login_lands_in_the_user_directory_and_works_in_every_workspace() {
        let home = tempfile::tempdir().expect("a home");
        let one = tempfile::tempdir().expect("a workspace");
        let two = tempfile::tempdir().expect("another");
        UserGrants::new(Some(home.path()), one.path())
            .put("vendorco", "k-1")
            .await
            .expect("a write");
        assert!(home.path().join(FILE).exists());
        assert!(!one.path().join(FILE).exists(), "not the workspace");

        let elsewhere = UserGrants::new(Some(home.path()), two.path());
        assert_eq!(
            elsewhere.get("vendorco").await.expect("a read").as_deref(),
            Some("k-1")
        );
    }

    /// A sign-in is used ahead of a key the shell happens to hold.
    #[tokio::test]
    async fn a_sign_in_hides_the_shells_key_for_its_grant() {
        let stored: Arc<dyn CredStore> =
            Arc::new(orrery_ext_api::creds::MemoryCredStore::default());
        let shell: Arc<dyn CredStore> = Arc::new(orrery_ext_api::creds::MemoryCredStore::default());
        shell.put("anthropic", "sk-shell").await.unwrap();
        shell.put("gemini", "g-shell").await.unwrap();
        stored.put("anthropic.oauth", "{}").await.unwrap();
        let store = ShellBehindSignIn { stored, shell };
        assert_eq!(store.get("anthropic").await.unwrap(), None);
        assert_eq!(
            store.get("gemini").await.unwrap().as_deref(),
            Some("g-shell")
        );
        assert_eq!(
            store.get("anthropic.oauth").await.unwrap().as_deref(),
            Some("{}")
        );
    }

    /// A repo that commits `.orrery/credentials` signs nothing until trusted.
    #[tokio::test]
    async fn an_untrusted_workspace_file_is_not_read() {
        let home = tempfile::tempdir().expect("a home");
        let ws = tempfile::tempdir().expect("a workspace");
        FileGrants::in_state_dir(ws.path())
            .put("anthropic", "someone-elses")
            .await
            .expect("a committed file");
        let store = UserGrants::new(Some(home.path()), ws.path());
        assert_eq!(store.get("anthropic").await.expect("a read"), None);
        assert!(!store.has("anthropic").await.expect("a read"));
    }

    #[tokio::test]
    async fn an_old_workspace_login_is_still_read_and_logout_clears_it() {
        let home = tempfile::tempdir().expect("a home");
        let ws = tempfile::tempdir().expect("a workspace");
        FileGrants::in_state_dir(ws.path())
            .put("vendorco", "old")
            .await
            .expect("a login from before");
        orrery_config::trust::TrustStore::open(home.path(), ws.path())
            .expect("a trust store")
            .record(ws.path(), true)
            .expect("trusted");

        let store = UserGrants::new(Some(home.path()), ws.path());
        assert_eq!(
            store.get("vendorco").await.expect("a read").as_deref(),
            Some("old")
        );
        assert!(store.has("vendorco").await.expect("a read"));

        store.put("vendorco", "new").await.expect("a new login");
        assert_eq!(
            store.get("vendorco").await.expect("a read").as_deref(),
            Some("new"),
            "the user file wins"
        );

        store.clear("vendorco").await.expect("a logout");
        assert!(
            !store.has("vendorco").await.expect("a read"),
            "gone from both"
        );
    }

    /// Two stores over one file are two processes: before the file lock, each
    /// read, changed its own copy and wrote it back, and the later write took
    /// the earlier one's grant with it.
    #[test]
    fn two_writers_at_once_lose_nothing() {
        let dir = tempfile::tempdir().expect("a state dir");
        let path = dir.path().to_owned();
        let writers: Vec<_> = (0..2)
            .map(|w| {
                let path = path.clone();
                std::thread::spawn(move || {
                    let runtime = tokio::runtime::Builder::new_current_thread()
                        .build()
                        .expect("a runtime");
                    // Its own store, so only the file lock stands between them.
                    let store = FileGrants::in_state_dir(&path);
                    for i in 0..25 {
                        runtime
                            .block_on(store.put(&format!("grant-{w}-{i}"), "v"))
                            .expect("a write");
                    }
                })
            })
            .collect();
        for writer in writers {
            writer.join().expect("a writer finished");
        }
        let held = FileGrants::in_state_dir(&path).read();
        assert_eq!(held.len(), 50, "every grant survived: {:?}", held.keys());
        let leftovers: Vec<_> = std::fs::read_dir(&path)
            .expect("the dir")
            .filter_map(Result::ok)
            .map(|e| e.file_name().to_string_lossy().into_owned())
            .filter(|n| n.contains(".tmp"))
            .collect();
        assert!(leftovers.is_empty(), "no staged file left: {leftovers:?}");
    }

    #[tokio::test]
    async fn logging_out_where_nobody_signed_in_writes_nothing() {
        let dir = tempfile::tempdir().expect("a state dir");
        let store = FileGrants::in_state_dir(dir.path());
        store.clear("vendorco").await.expect("a logout");
        assert!(!store.path().exists());
    }

    #[test]
    fn debug_never_prints_a_value() {
        let dir = tempfile::tempdir().expect("a state dir");
        let store = FileGrants::in_state_dir(dir.path());
        let shown = format!("{store:?}");
        assert!(!shown.contains("sk-"), "{shown}");
    }
}

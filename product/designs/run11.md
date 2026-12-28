# Run 11: Orrery Desktop always opens, with your last good setup

Item: `Fmy5otaf90p` (crash, P1).

## 1. Problem

Someone with folders and sessions in Orrery Desktop starts it, and it does not open. One file, `config-ade.toml`, holds the whole setup, and the
start ends on any mistake in it: a slip in a hand edit, a key of a newer version, a file cut by a power loss. On a Mac nothing is said at all. An
empty file is worse: it reads as an empty setup, and the next save makes that true.

Limits: the file stays the setup (decision 0003), no hidden state decides over it; a mistake is still said, with its line; nothing acts by itself
while the file cannot be read (run 8); the person's file is never changed without a press.

**Done means:** with any content in the file, the window opens. A file that does not read: the last setup that did is shown, the footer says the
file, the line, the reason and the time of that setup, and one press goes back to it with the bad file kept beside. A key Orrery does not know is a
notice, and the rest applies.

## 2. Patterns found (2026-12-28)

1. **In Orrery:** an extension's manifest drops unknown keys with a warning (`drop_unknown_key`, `orrery-ext-api/src/manifest.rs`, decision 0104
   §10). `atomic.rs` writes a whole file or none. `AdeConfig::unread` holds a no while a file cannot be read. A view that does not compile keeps its
   last good build (decision 0147 §2). The journal sets a bad file aside as `config-writes.unreadable-<seconds>.json`. The footer has a lasting line
   with a button (the restart's offer).
2. **Zed** says "Invalid settings file" with the reason and an "Open settings file" button, gone once the file reads
   ([commit](https://git.secluded.site/zed/commit/efbf7ada286f06da79493843c0042fca3e859e13)). What it does with the settings before was not found.
3. **One rolling copy**, written whole and synced, read when the main file fails
   ([write-up](https://dev.to/constanta/crash-safe-json-at-scale-atomic-writes-recovery-without-a-db-3aic)).
4. **Sync before the rename**, or a power loss can leave an empty file ([ext4 discussion](https://lwn.net/Articles/322848/)). Nothing was found on NTFS.

Choice: 1 with 2, 3 and 4. No new package.

## 3. Impact

`orrery-config` (`ade.rs`, `atomic.rs`), `orrery-ext-api` (one function made reachable), `clients/app` and `clients/desktop` (each reader, the
start, the shell calls), the desktop's footer, its mockup, `docs-site/use/desktop.md` and `reference/config-keys.md`, a new decision. The terminal
only reads the file in `orrery machine` and the imports. Windows and Mac. No wire change, no invariant touched.

## 4. Options

| | Solves it | Fits | Speed | Safe | Simple | Undo | |
|---|---|---|---|---|---|---|---|
| A. Open with defaults and say why | 2 | 4 | 5 | 3 | 5 | 5 | sessions seem gone |
| B. **One kept copy, one read for all, unknown keys as notices** | 5 | 5 | 4 | 5 | 4 | 5 | chosen |
| C. Sessions in a database | 4 | 1 | 4 | 4 | 1 | 1 | against decision 0003 |
| D. A history with undo | 5 | 3 | 3 | 4 | 2 | 3 | more than asked |

## 5. Decision

B. We give up: a typed key that does not exist no longer stops the start, it is only said. Written as decision 0200, **proposed**.

Not done on purpose: the bad file is never replaced by itself. A person in the middle of an edit would lose it.

## 6. Design

**`orrery-config`**

- `atomic::write_synced(path, bytes)`: as `write`, with the temp file synced before the rename. Used by the three writes of `ade.rs` and the kept
  copy, not by the node's files: a sync is 3 ms here, and 50 ms one time in twenty.
- `AdeConfig::parse` takes a file with unknown keys; `parse_noting(text, file) -> Result<(AdeConfig, Vec<String>), AdeError>` also gives a line for each,
  with the keys its table knows. Reuses `drop_unknown_key`. A wrong value or bad TOML still fails, and the message starts with `line N: `.
- A file in **trouble**: it exists and cannot be read, does not parse, or is blank while the kept copy has folders or sessions. A missing file is
  no trouble: that is how someone starts afresh.
- `keep(path)`: writes `config-ade.last-good.toml` beside the file when the file reads and its bytes differ from the copy's. Never when the file has
  no folder and no session and the copy has some. On Unix the copy is made with the mode of the file.
- `in_force(workspace) -> InForce { config, trouble: Option<Trouble { file, message, kept: Option<u64 seconds> }>, notes: Vec<String> }`: never fails.
  The person's file, or the copy, or the defaults; then the workspace's when it is trusted and reads, else it is skipped and is the trouble (no copy
  is kept in a repository). With trouble, the switches of `unread()` hold over what was read. An unknown key in `[feedback]`, or an unknown table,
  turns error reports off; one in `[updates]` turns updates off: it may be a no with a slip in it.
- `text_in_force(path) -> String`: the person's file as text, or the copy's, or nothing, for the readers that work on the document.
- `edit` refuses a file in trouble, the blank one too, with the way out in the message. Nothing is written over it.
- `put_back(path) -> Result<PathBuf, AdeError>`: under the lock, only while the file is in trouble and a copy is there: the bad bytes go to
  `config-ade.unreadable-<seconds>.toml`, then the copy's text goes into the file. A link stays a link.

**`clients/app`, `clients/desktop`**

- Every reader uses `in_force` or `text_in_force`: start, `about`, `machines`, `surfaces`, `saved`, `notify`, `fsops`, `sessions` lists and tabs,
  `update`, `log`. `feedback` refuses while there is trouble, as now. `layout::AdeConfig::load` no longer fails: a height that does not read is
  dropped with a note.
- The start keeps the copy after a good read, the watch after each settled change. `config.changed` carries `{ problem?, kept?, notes }`, and
  `orrery.configState` answers the same for the shell's start. `orrery.configPutBack` does `put_back` and answers the file set aside.
- With trouble, `about` says the welcome was seen: nobody with a broken file gets the first-start screen.

**The footer**

- Trouble is a lasting line: `config-ade.toml is not read: line 41: expected "=". Showing your setup from 14:32.` with **Open the file** and
  **Use that setup**. Without a copy: `Showing the defaults.` and only the first button. It goes by itself when the file reads again. Dismiss hides it until the
  next change, and it stays in the notices.
- After **Use that setup**: `✓ Your setup from 14:32 is back. The file that did not read is beside it: config-ade.unreadable-….toml`.
- Each note once per start and per change, as a plain notice.

**When a part fails:** the copy cannot be written: one line in the log, the app goes on. The copy does not read either: the defaults, and the line says so.

## 7. Shared pattern

"Settings are read through one door that cannot fail" (`in_force`), added to `product/patterns.md`. Every reader listed above uses it.

## 8. Tasks

1. **A, Rust core:** `orrery-ext-api/src/manifest.rs`, `orrery-config`.
2. **B, the app's Rust:** `clients/app/src`, `clients/desktop/src` and their tests. Uses A's functions by the signatures above.
3. **C, what is seen:** `clients/desktop/ui`, `design/desktop`, `docs-site`, decision 0200 and its row.

No file is shared.

## 9. Targets

- Tests, each seen failing first: bad TOML, a wrong value, an unknown key at the top, in a table and in a `[[tabs]]` row, a cut file, a blank file with
  and without a copy, no copy, a bad copy, a bad workspace file; `edit` refuses each; `put_back` keeps the bad bytes; `keep` never replaces
  sessions with none; a link stays a link; the copy's mode on Unix.
- The real app opens with each of: bad TOML, blank, an unknown key, a bad height. Seen in the window.
- Speed: `in_force` on a 26 KB file within 1 ms of `load` now, and the start not slower by more than 5 ms.
- Security: a workspace that is not trusted still says nothing; the copy is never more readable than the file; no no is lost.

## 10. Way back

Revert the commit. `config-ade.last-good.toml` is then an unused file.

## 11. After the attack (wins over the sections above)

1. **Trouble is a state of the window.** While it lasts no tab, folder or session is saved, and a new session is refused before a worktree is made.
   When it ends (a hand fix or a press) the window reads sessions, then tabs, again before it may save. Else its old tabs go over the good file.
2. **Unknown keys are found with `serde_ignored`** (one small crate, MIT or Apache, what Cargo does with the same `toml`), not with
   `drop_unknown_key`: that one can take the same key name out of another table. `deny_unknown_fields` goes from `ade.rs`. Each key comes with its whole
   path, 200 rows in one pass; one notice names up to three and says how many more. `orrery-ext-api` is not touched; its fault goes to the bucket.
3. **`keep(path, start)`:** at the start a copy is never replaced by a file with fewer folders and sessions together (a cut file can still read).
   While the app runs, each settled change that reads and is not blank is copied, so what someone deletes stays deleted.
4. **`put_back` keeps a no.** The bad text is looked through line by line: `errors = false`, `url = ""` or `key = ""` under `[feedback]`, `mode = "off"`,
   `service = "ask"` or `extensions = false` under `[updates]` are set in the file that comes back.
5. **Only the copy is synced.** It is written by the watch's thread. The file itself is written on the window's thread by Settings, where a sync can
   take 50 ms. A power loss can still cut the file; the copy then has the setup of a second before. No `write_synced` for the rest.
6. **The copy, the blank check and `put_back` are for the person's file only,** never a workspace's: a repository could ship a copy. A bad
   workspace file is skipped: `Your own setup applies.`
7. The copy and the file set aside are made with mode 0600 on Unix, the second with `create_new`. If the bad bytes cannot be kept, nothing is put back.
8. `feedback` uses the same door in its three places and refuses with trouble. `fsops` (which folders git may remove) and `worktree_path` read the
   person's file strictly, never the copy. The list of sessions is worked out without a write during trouble.
9. `line N: ` is said when the reader knows it; a double name has none. A bad `[layout.height]` is dropped with a note.
10. Machines of the last good setup are still connected: they were the person's a moment ago. **Limit**, documented.
11. **Open the file** uses the system's app for it, as `orrery.openLog` does: `orrery.openConfig`.
12. **Limit:** a value that only a newer version knows (not a key) is still trouble, so an older app shows the last good setup and saves nothing.

**The interface between the parts**

```rust
// orrery_config::ade
pub struct Trouble { pub file: String, pub message: String, pub kept: Option<u64>, pub yours: bool } // yours: the person's file, not a workspace's
pub struct InForce { pub config: AdeConfig, pub trouble: Option<Trouble>, pub unknown: Vec<String> }
pub fn in_force(workspace: Option<&Path>) -> InForce;
pub fn text_in_force(path: &Path) -> (String, Option<Trouble>); // the person's file
pub fn keep(path: &Path, start: bool) -> std::io::Result<()>;
pub fn put_back(path: &Path) -> Result<PathBuf, AdeError>;       // the file set aside
```

Shell: `orrery.configState` and the event `config.changed` both give
`{ problem?: string, file?: string, kept?: number (seconds), yours?: boolean, unknown: string[] }`; `orrery.configPutBack` gives `{ aside: string }`;
`orrery.openConfig` gives `{}` or a refusal. `orrery.about`'s `welcome.seen` is true during trouble.

**While building:** `keep(path)` has no `start`: the rule only held until the first change, seconds later. A file cut exactly between two rows still
reads, with fewer sessions, and is taken as it is (a limit; a power loss leaves an empty or a zeroed file, not that). The code is in
`orrery-config/src/kept.rs`, given out through `ade`.

**As built, different from the design:**
- `config_watch::writable` is the one refusal: every write of the app's own asks it, with the way out in the words. Settings cannot repair its own
  bad value during trouble: the file is fixed by hand, or the setup before is put back.
- A bad workspace file does not stop saves in the person's file. It does turn off what acts by itself.
- The notice says "Orrery ignores a line of config-ade.toml", because a height that does not hold is there too.
- A session naming a folder that is not there is trouble. The start refused it before; while the app ran it was moved to `home`.
- The start keeps the copy also when the workspace's file is the bad one.
- New files: `orrery-config/src/kept.rs`, `desktop/ui/trouble.ts`, `app/tests/config_start.rs`, `desktop/tests/trouble.rs`.
- **After the reviews:** Use that setup compares the bad file's lines with the copy's; a new line about reports, updates or the recipient
  turns them off, and the notice says which (`kept::touched`). An emptied file is trouble whenever the copy held anything. A row with an
  unknown key does not start (`odd` in `orrery.sessions`). A workspace's bad file holds the tabs too. `edit` refuses a wrong value before
  the change, not only after.
- **Left:** `rereadIn` is quadratic in tabs (200 tabs: about 40,000 short strings, once per recovery); a save parses the file more than
  once (about 1 ms each, on the worker); `git worktree add` during trouble is refused by the window only.

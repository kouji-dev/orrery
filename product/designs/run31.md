# Run 31: Deleting, reading and finding again do what they say

Items: `Fmy5lx88nq1`, `Fmyao8ttpx2ps`, `Fmyb5k0tsqbse`, `Fmyazq7mv0o61`, and `Fmyb90a2ivs9g`, asked by the user during the run. Paths are under `harness/` unless noted. Read from the code by two agents, then attacked.

**For the review: look here first**
- Delete's question says what goes before anything stops: ignored files such as `.env`, commits on no other branch (the branch stays), files not committed (the worktree stays).
- An agent still never removes a worktree.
- `DiffStay` is one new part of the kit; a view in an older app falls back to `DiffView`.
- `node.json` gains `born`. The skill's old texts are kept as hashes.
- The fifth fix of this group, a view's calls on its own session's machine (`Fmyb7jpgoip94`), has its own run: it changes what `focused()` means for every extension.

# 1. Fmy5lx88nq1: Delete really removes the worktree

## Checked in code
- **Still broken.** `COMMON_DIR` (clients/desktop/ui/spawn.ts:67) matches no arm of `git_allowed` (clients/app/src/fsops.rs:107-142). lifecycle.ts:243 calls it after `over()` (368-369), so the session is already stopped. orrery_session.rs:97 fakes the answer.
- **Waiting for the end is done** (run 27): `closeForGood(session, true)`.
- **`branch -d` refused after the worktree went:** the session is kept, pointing at a missing folder (lifecycle.ts:246-249).
- **Half-deleted folder:** from what I know of git's source (not reproduced), `worktree remove` deletes files, and on failure still forgets the worktree.
- **Ignored files** (`.env`) are deleted silently. So are commits on a detached HEAD. git refuses neither.
- **Other machines, the description is ahead of the code:** `orrery.git` refuses them (fsops.rs:54-59), and New session makes no worktree there.

## Options
- **A:** one host call that checks and removes. Cleaner, but it is the separate item Fmy5pzgd5ik.
- **B (chosen):** a few exact read-only shapes in `git_allowed`, parsed by pure functions in spawn.ts.

## What git is asked
All reads use `--no-optional-locks`.

| For | Command | Where |
|---|---|---|
| Main repository | `rev-parse --path-format=absolute --git-common-dir` | worktree |
| Not committed, ignored, detached | `status --porcelain=v1 -z --branch --untracked-files=all --ignored=matching --ignore-submodules=none` | worktree |
| Commits only on the branch | `rev-list --count refs/heads/B --not --exclude=B --branches --remotes` | worktree |
| Commits on no branch | `rev-list --count HEAD --not --branches --remotes --tags` | worktree |
| Submodule | `ls-files -- .gitmodules` | worktree |

- **Cost:** `status` is the slow one: 0.3 s here (4,480 files), possibly seconds on a very big repository. `matching` lists an ignored folder without walking it. The others are quick (0.08 s for `rev-list`).
- **No main branch or no remote:** nothing guesses a main branch. "Not merged" means "on no other branch and no remote".
- **Squash merges** count as not merged, so the branch stays.

## Changes
**clients/app/src/fsops.rs**
- `git_allowed`: the five shapes above, `Ok(true)`. Both `B` in the `rev-list` must be equal and `plain`. Update the refusal text and doc comment.
- Split `git()`: it looks up `made`, then calls new `pub fn git_in(folder, args, made)`, so a test can use real git.
- New `fn free(dir) -> Result<(), String>`, called before `worktree remove`, Windows only. It renames the folder to `<dir>.orrery-removing` and back. A folder in use refuses the rename, so nothing is deleted. Retry for 2 s, since handles linger after a program ends. If the rename back fails, the error names both paths.

**clients/desktop/ui/spawn.ts** (pure)
- Constants `STATUS`, `SUBMODULES`, `LOOSE`, and `onlyOn(branch)`.
- `parseStatus(out): { dirty, files, folders, sample, detached }`. With `-z`, a rename has a second field to skip.
- `interface Look { dirty; loose; submodule; shared; files; folders; sample; only: number | null; stays?: string }`
- `worktreeWords(look, branch): { line?: string; tick?: string; dropBranch: boolean }`
- `dropWorktreeArgs(dir, branch)` stays; pass `undefined` when `dropBranch` is false.

**clients/desktop/ui/lifecycle.ts**
- `lookAt(s): Promise<Look>`. No git call when the session is on another machine, its row has no branch (`made_of` would refuse), or another session's directory is this folder or inside it.
- `dropWorktree` returns the line to say. A refused `branch -d` no longer throws: the worktree is gone, so the session goes and the line says the branch stays.
- `remove`: the question opens at once and `lookAt` fills a signal. On yes with the tick:
  1. `over()`.
  2. `lookAt` again. Different: remove nothing and ask again with the new counts ("A write knows what it replaces").
  3. `worktree remove`.
  4. `branch -d`, if `dropBranch`.
  5. `removeSession`.

**clients/desktop/ui/bits.tsx**
- `Question.tick` becomes `() => string | undefined`; add `more?: () => string | undefined`, drawn under the text. They must be functions: asking.ts:28 spreads the question, which would freeze a getter.
- In `yes`, `on = !!q()?.tick?.() && ticked()`.

## The question
Title and first sentences as today. Then:

| State | Line | Tick |
|---|---|---|
| Looking | Looking at its worktree… | none |
| Clean | none | Also remove its worktree and branch fix |
| Ignored files | 2 files and 1 folder that git ignores, such as .env, go with its worktree for good. | same |
| Commits not merged | 3 commits are only on branch fix, so the branch stays. | Also remove its worktree |
| Branch gone or renamed | Branch fix is not there any more. | Also remove its worktree |
| Not committed | Its worktree stays: 4 files are not committed. | none |
| Detached | Its worktree stays: 2 commits in it are on no branch. | none |
| Submodule | Its worktree stays: it has a submodule, and git does not remove those. | none |
| Shared | Its worktree stays: 1 other session works in it. | none |
| Folder gone | Its worktree is gone already. | none |
| No branch in its row | Its worktree stays: its session names no branch. | none |
| Other machine | Its worktree stays on devbox: remove it there with git worktree remove. | none |
| git failed | Its worktree stays: git could not say what is in it (git's words). | none |

- Several blockers join in one line. "Delete" always works without the tick, also while looking.
- `sample` is a repository's text: one plain line, 40 characters at most.

**After the yes (footer)**
- Done: "Removed the worktree and branch fix (was 1a2b3c4)."
- Branch refused: "Removed the worktree. Branch fix stays: (git's words)".
- Changed while stopping: "fix is stopped. Its worktree changed meanwhile, so nothing was deleted", and the new question.
- Folder in use: "fix is stopped and kept, and its worktree is whole: a program still uses (folder). Close it, then delete the session again."
- Row not saved: "Its worktree is removed, but the session could not be: (why)". The next Delete reads "gone already".

**Undo:** none for a worktree session, as today.
- Can come back: a kept branch, with `git worktree add`; a deleted one, with `git branch fix 1a2b3c4`.
- Cannot: ignored files and what ran. Uncommitted work never goes.

**`orrery.session.remove`:** unchanged. It always asks for a worktree session, shows no tick, never removes a worktree or branch, and notes "its worktree stays on disk". It refuses when:
- the session changed, or it is set in a repository's file;
- config-ade.toml is not read, or cannot be saved;
- the person said no, nobody answered in 20 s, or another question waits;
- the session did not stop.

## Tests
- **tests/common/mod.rs, `Node::on`:** for `"git"`, run the real `git_allowed` first and answer its refusal. Every command any desktop test sends is then checked. This fails today on `COMMON_DIR`.
- **fsops.rs:** `delete_may_look_at_a_worktree_and_nothing_more` (each shape, near misses refused); `a_folder_in_use_is_not_touched` (Windows: a child's working directory, an open file in a subfolder); `a_watched_folder_is_free` (Windows, a `notify` watcher).
- **spawn.test.ts:** `parseStatus` (rename, detached, spaces); `worktreeWords`, each row.
- **New tests/delete_worktree.rs**, real git in a temp repository through `git_in`:
  - `the_tick_removes_the_worktree_and_its_merged_branch`
  - `commits_on_no_other_branch_keep_the_branch`
  - `uncommitted_files_offer_no_tick_and_stop_nothing`
  - `a_file_written_while_it_stops_asks_again`
  - `a_repository_with_no_main_and_no_remote`
  - `a_shared_folder_offers_no_tick`
- **orrery_session.rs:** its fake must answer the new reads; the tests keep their names.

## Limits and left out
- Outside Windows, a program not started by the session can lose its folder.
- A program can still open a file between the rename and git's delete.
- Left out: the check on another machine (needs a new node message and version; no such worktree is made today), removal by an agent, removal despite uncommitted work, removing submodules, Undo of a removal.

# 2. Fmyao8ttpx2ps: the change you read stays

## Checked in code
- **Changes:** right. `{diff()}` (changes/views/desktop.tsx:399) reads `picked()` (543), whose objects are new at each read of git. `sides` already ignores equal texts (156), but the view is remade anyway.
- **"Key: file + staged side" does not apply here.** The dialog shows each file once, against the last commit. The key is the path.
- **Review:** `{pane()}` (review/views/desktop.tsx:478) reads `file()`, new per list, and `version()`, bumped by any patch.
- **"Each letter of a draft" is only true in an app with no threads** (`queueDiff`, 628-636). Today comments are typed in the app's own box. Fix both: the extension also runs on older apps.
- **Terminal drawings are not affected:** Changes has no DiffView there; Review draws one per hunk (panel.tsx:210).
- **nsh:** new texts in the same DiffView keep the scroll offset in points, but clear the selection and unfolded lines (controller.rs:234, 838-868; review.rs:264).

## Options
- **A:** only stop remaking. Free, but lines the agent adds above in the same file still push yours away.
- **B (chosen):** A, plus one small kit part that puts the place back. In an older app it falls back to `DiffView`, so A still holds.

## Changes
**Kit**, clients/app/ui/sdk/ui.tsx and its declaration in clients/app-sdk-ts/src/ui.ts: `DiffStay(p)`, same props as `DiffView`.
- It remembers the offset (`onScroll`), the changes (`hunks()`) and their boxes (`onHunkBoundsChange`) with the texts they belong to. Events for other texts are ignored.
- When the texts change: take the last change starting at or above the top of the view, find the one with the nearest **old** line number, and set the offset to its new top plus the same distance. The committed side does not move when an agent edits.
- For a `patch`, `hunks()` counts lines of the joined hunks, so old numbers are read from the `@@` headers.
- Set once at once and once after 50 ms (as Files' `restoreView`), unless the person scrolled meanwhile.
- Pure function: `stayAt(was, now): number`.

**changes/views/desktop.tsx**
- `choose` sets `pick` and `sides` in one `batch`.
- `shows = computed(...)`, a word: none, folded, reading, failed, diff.
- `texts = computed((prev) => sides ok ? sides : prev)`, as `keep` (98) does.
- `content = computed(...)` keyed on `shows()` and `pick()` only. Its DiffPane reads `texts().old`, `texts().new` and `layout.form()` in JSX props, which are getters.
- `diff()` becomes one node made once, like `listPane`, holding `{bar()}` and `{content()}`.

**changes/views/diffpane.tsx:** `Notes.at` becomes `() => Spot[]`, the notes object is made once, and it draws `kit.DiffStay ?? DiffView`.

**review/views/desktop.tsx**
- `shownPatch = computed((prev) => ...)` replaces `kept`; `patchText = computed(() => filePatch(...))`, a string, so an equal re-read changes nothing.
- The same `shows` / `content` split, keyed on `shown()`.
- `queueDiff`: annotations read `draftAt` (side and line), never the draft's text. `editor()` and `saved()` read `draft()` and `comments()` inside props: they are drawn once now, so today's captured values would go stale.

**Boxes in the diff:** `renderAnnotation` stays keyed by thread id and still looks up what changes inside its props.

**One part for all?** Yes for the place: Changes and Review share `DiffStay`. No for the remaking, which each view must fix itself. Files' Changes form is more than this fix: `body()` (file.tsx:1410) remakes it only when its own file is read again, and it has its own first-change jump and f7. It can take `DiffStay` later.

**Failure paths:** file leaves the list: "Pick a file", as now. Own file fails to read: error with Try again, and the place is lost. A dead ref: the plain offset stays.

## Tests
- **sdk unit test for `stayAt`:** added above, removed above, its change gone, no changes, patch numbering.
- **New tests/diff_stay.rs:** `lines_added_above_keep_the_change_at_its_height`; `a_thread_box_in_the_diff_keeps_the_place`.
- **changes_dialog.rs:** `another_files_change_keeps_the_scroll_and_the_marked_lines` (same DiffView node id); `its_own_change_keeps_the_place`; `another_file_opens_at_its_top`.
- **review_view.rs:** the same three, plus `typing_a_draft_makes_no_new_diff_and_keeps_the_field` in an app with no threads.
- **Must stay green:** `a_thread_drawn_between_the_lines_shows_what_changes_in_it`, in both files.

## Limits
- When the shown file itself changes, marked lines and unfolded lines are lost: nsh clears them.
- Lines added inside the change you read, above your line, still move it.
- Not done: Files' Changes form, Git graph, a place remembered per file.

# 3. Fmyb5k0tsqbse: a corrected clock

**Checked**
- True: `core/crates/orrery-cli-core/src/cmd/cluster.rs:185-199`. It is the **only** place that compares.
- `clients/app/src/node.rs` reads the address and connects (`recorded`, 1051). Updates and handoff compare nothing.
- Everything else calls `running` or `is_node`: `node.rs:1739,2080,2086,2148,2352,2442,2659,2701,2839`, `cloud.rs:846,872`, `attach.rs:275`, `ext.rs:872`.
- Worse than reported: `node down` then deletes the live node's record (`node.rs:2443`).

**Options**
- A: a mark compared for equality.
- B: ask the recorded address. Rejected: a slow node reads as dead, and another program may hold the port.
- **A.**

**Changes**
- `orrery-platform/src/lib.rs`, trait `Processes`: `fn birth_mark(pid: u32) -> io::Result<Option<String>>`, by default `born(pid)`'s `started` as text. Windows and macOS keep an absolute start, so a reboot changes it.
- `linux.rs` overrides it: `<boot_id>:<ticks>`, from `/proc/sys/kernel/random/boot_id`. The same pid and ticks after a reboot do not match.
- `cluster.rs`: `NodeFile` gains `#[serde(default, skip_serializing_if = "Option::is_none")] pub born: Option<String>`. `is_node`: mark recorded and readable, equality decides; otherwise today's rule.
- `node.rs:1942`: writes its own mark, `None` when unreadable.

**Old and new.** Old node, new program: no `born`, today's rule. New node, old program: the unknown field is ignored and `started_ms` is still written. The reader's version decides: an old `orrery` keeps the bug.

**Tests**
- `cluster.rs`: `a_corrected_clock_does_not_hide_the_node` (real mark, `started_ms` 1000), `another_mark_is_not_the_node` (right time, wrong mark), `a_record_without_a_mark_keeps_the_old_rule`
- `linux.rs`: `the_mark_names_the_boot`
- `orrery-cli/tests/node.rs`: the record holds `born`

**Docs.** One line at `docs-site/automate/serve-attach.md:42`.

**Limits.** A node already running from before the update keeps the bug until it restarts. `alive(pid)` in the restart wait stays by pid only.

# 4. Fmyazq7mv0o61: the installed skill updates

**Checked**
- True: `core/crates/orrery-skills/src/agents.rs:35`. An untouched v0.30.21 skill reads "Changed by you and kept", with no Update button, and uninstall leaves it.
- One text was ever released (v0.30.17 to v0.30.21, harness-v0.6.0 and 0.6.1). It changed twice since.

**Options**
- A: keep every old text in the code.
- B: keep its SHA-256.
- **B:** one line per change; `sha2` is already a workspace dependency.

**Changes** (`agents.rs`)
- `PAST_SKILLS` becomes `SKILL_HASHES: &[&str]`, every text ever committed, LF line ends, the current one included:
  - `4f58244d5fb24cbc2e5180862bbbd38ecdcd828dbfd622bea3f3f8da6e4b3269` (released)
  - `6275ab625499df9132824824360b749ca7c5a68e988decefef1fed43a00af845`
  - `ad394211d2df28a77394699eab72470eacb794a81c7704e8b59c990ac1241372` (now)
- `skill_state`: equal to today's text is Current; a known hash is Old; anything else is the person's.

**The guard**, test `todays_text_is_known`: the hash of today's text is in the list, else it fails with "add this line, never replace one"; and the released hash above is asserted
by name. A first draft read the texts from git's history, which made CI clone all of it: more than the risk is worth, since only a released text matters.

**Other tests.** `a_released_text_is_old_and_replaced` and `a_released_text_is_removed_by_uninstall`, both also with CRLF, from a fixture of the v0.30.21 text.

**Docs.** None: `desktop.md:1460` becomes true.

**Limit.** Replaced on Update, `orrery skills update` or install, not at start: decision 0189 §8 says a start never rewrites.

# 5. Fmyb90a2ivs9g: big files open

**The user:** "we need the ability to read longer files ... I'm not able to open a JSON file that is over one megabyte", from Files or from Changes.

## Checked, in the code and in the real window

- Changes refuses over 1 MB (`changes.ts` `HUGE`, three places, and `panel.tsx:157`). In Files, one click on a **changed** file opens Changes, so both say it.
- Files opens a 1.2 MB JSON of 73,000 lines at once, its changes too, and one of 1.4 MB on a single line. Over 4 MiB the node refuses (`VIEW_CAP_BYTES`, `orrery-transport/src/view.rs:960`).
- The limits are ours. Measured in a debug build: the Editor takes 10 MB in 0.25 s, 20 MB in 0.7 s, 50 MB in 1.4 s (360 MB more memory); 100 MB stops the view (its heap). A `DiffView` of
  10 MB with one change: 83 ms.
- 4 MiB a message stays: a frame is 16 MiB at most, and the relay the same.

## Options

- A: raise the 4 MiB. Refused: one answer of 20 MB blocks an SSH or relay link, and 16 MiB is the frame's end.
- **B: read in parts.** One optional field on `view.read`, any size, nothing new to trust: the same path check on every part.

## Changes

- **Node** (`orrery-proto/src/view.rs`, `orrery-transport/src/view.rs`): `view.read` takes `from: Option<u64>` (a byte). With it the answer is at most 4 MiB from there, ended after its last line
  end (else at a whole character): `{ text, to, size, modified, lossy? }`. Without it, as today. Read by seeking, never the whole file.
- **SDK**: `readTextPart(path, from): Promise<Result<{ text; to; size; modified; lossy? }>>`, documented. An older node answers "too large" as today: the view says which machine to update.
- **Files**: `loadFile` meets "too large" -> parts, one after the other, joined, up to **20 MB**: whole, read only. The bar says how much is read (`Reading 8 of 18 MB…`), and another tab cancels it. A file that
  changes between two parts (`modified`, `size`) starts again once, then says so.
  Over 20 MB: one part at a time: `Part 3 of 54 · 8 to 12 MB of 213 MB`, First, Previous, Next, Last. Find looks in the part shown, and says so. Line numbers count from the part's start, and it says so.
  Only the large file in front keeps its text; another one is read again when shown. A large file that grows (a log) is not read again by itself: `Changed on disk · Read again`.
  No JSON key colours, folding of keys by us, blame or Changes form over the edit limit (2 MB) when they cost a pass over the text per key or per read: measure.
- **Changes**: both sides up to 4 MB (`git show` and a read answer 4 MiB at most): drawn whole, as now. Over it: git's own patch against `HEAD` (`diff HEAD`, 3 lines around) in the same `DiffPane`, with
  `This file is 5.1 MB: its changed lines and 3 around each are shown`. A patch over 4 MB, or a new file over 4 MB: its size, and **Open in Files**. Binary as today.
  A worst case (4 MB, every line changed, or lines moved) must not hold the window: measure; past a limit of changed lines the patch is drawn instead.

## Tests

Node: `a_large_file_is_read_in_parts_that_join_to_the_file` (LF, CRLF, 3-byte characters across the cut, one line of 9 MB), `a_part_past_the_end_is_empty`, `a_part_of_a_file_outside_is_refused`.
Files: a 6 MB file opens whole and read only; a 25 MB one by parts, Next and Last; a file changed between parts; an older node. Changes: 1.2 MB draws; 5 MB draws its patch; a new 5 MB file offers Files.

## Limits

Read only over 2 MB. No jump to a line in a file read by parts. Over 20 MB no Changes form in Files: Changes has it. Search, Tables, Review and the language servers keep their limits.

# Docs and boards (repository root)
- **docs-site/use/desktop.md:** 274-276 and the Limits at 285-291 (what the question says, the branch that stays, a folder in use, other machines).
- **docs-site/use/desktop-extensions.md:** Changes and Review, one line each on the place and its limits.
- **docs-site/extend/components.md** (near 244) and **views.md** (near 795): `DiffStay`, with the fallback for older apps.
- **design/desktop/desktop.dc.html:** near `session-menu` (442), a "Delete a worktree session" board with the states above; one note each on `changes-dialog` (430) and `view-review` (1408).
- **clients/desktop/CHANGELOG.md**, the Changes and Review READMEs, and review's version (0.1.3 to 0.1.4). Check whether run 30 already takes changes 0.2.5.
- **product/patterns.md:** add both users to "A write knows what it replaces" and "Ending a session waits". New pattern: "What holds a place is made once".

# Parts (three builders, no shared file)

| Part | Owns |
|---|---|
| W, worktree | `clients/app/src/fsops.rs`; `clients/desktop/ui/{spawn,lifecycle}.ts`, `spawn.test.ts`, `bits.tsx`; `clients/desktop/tests/{common/mod,orrery_session,delete_worktree}.rs`; `docs-site/use/desktop.md`; `design/desktop/desktop.dc.html` |
| D, diff | `clients/app/ui/sdk/ui.tsx`, `clients/app-sdk-ts/src/ui.ts` and the `stayAt` test; `extensions/views/{changes,review}`; `clients/desktop/tests/{diff_stay,changes_dialog,review_view}.rs`; `docs-site/extend/{components,views}.md`; and section 5's part in Changes |
| L, large files | `core/crates/orrery-proto/src/view.rs`, `core/crates/orrery-transport/src/view.rs`; `clients/app/src/host.rs`, `clients/app/ui/sdk/app.ts`, `clients/app-sdk-ts/src/index.ts`; `extensions/views/files`; `clients/desktop/tests/files_large.rs`; `docs-site/use/desktop-extensions.md` |
| N, node and skill | `core/crates/{orrery-platform,orrery-cli-core,orrery-node,orrery-skills}`, `core/crates/orrery-cli/tests/node.rs`, `Cargo.lock`; `docs-site/automate/serve-attach.md` |

The changelog, `patterns.md` and this file: the main agent.

# Targets

- Delete with the tick, on a real repository: worktree and merged branch gone; nothing lost that the question did not name.
- Nothing stops before the question is answered; a folder in use on Windows keeps every file.
- The question shows at once; the look at a worktree of 4 500 files takes under 1 s.
- Another file's change, or a letter of a draft, makes no new diff: same node, same scroll.
- A node whose clock moved by 5 s is found; the same pid after a reboot is not.

# Attacks on this design
1. **The agent writes between the check and the stop.** A second look after the end asks again. git's refusal is still last.
2. **`status.showUntrackedFiles=no` could hide new files from git's own refusal.** Our check passes the flag explicitly.
3. **Orrery's own file watcher could make every folder "in use".** `notify` opens with share-delete, so it should not. `a_watched_folder_is_free` proves it first. If it fails, close the session's views before removing.
4. **The rename may not detect every open file.** I did not verify this on Windows. H writes `a_folder_in_use_is_not_touched` before anything else; if it fails, `free` needs another way.
5. **Detached commits would vanish and git allows it.** Added as a blocker.
6. **`pick` changes before `sides`, so new notes meet old texts.** Hence the `batch`.
7. **`DiffStay` jumps when a thread box grows or lines unfold.** It acts only when the texts changed.
8. **nsh may run a child expression twice and keep one node** (file.tsx:1060). Hence `computed` nodes; refs from the lost copy are ignored.

**Risk to know:** on a very big repository the tick can appear seconds after the question. Delete works meanwhile and leaves the worktree.
**Skipped:** the check on another machine, which you asked for. It needs a node change, and Orrery makes no worktree there.

# Asked during the run: file icons on a black square

`README`, `CHANGELOG`, `.log`, `.diff`, settings and document files had a black square behind their icon, in every list that draws `FileIcon`. The set puts `fill="none"` on the whole
drawing and an invisible box first; `scripts/dev/file-icons.mjs` skipped the drawing's own fill, so the box came out black. Fixed in the generator; made again from the same 5.41.0: those six
changed, nothing else. A test refuses such a box. Seen in the real window.

## Built, and what differs

- **Found by the tests, older than this run, fixed here:** `watch` (clients/app/ui/sdk/app.ts) made its listener inside the caller's effect. The
  toolkit drops such a listener when the effect runs again, so Review, Git graph and Pull requests stopped following their folder at the first
  change of the app's state. `watch` leaves the effect first. Every view and extension gets it.
- **Comments in a diff that keeps its place:** their line numbers belong to the new text, so `DiffStay` hands them over with it. Given earlier, the
  place was measured with the box on another line, and the diff moved by the box's height.
- **A branch git will not delete:** the line said is git's `error:` or `fatal:` one. Newer versions of git print a warning before it.
- **The node tests of `orrery-cli`** no longer take `ORRERY_HOME` from the shell that runs them: it beats the test's own home. 41 other test
  files still do (in the bucket): run them with it unset.
- **New boxes alone never end keeping the place** (`DiffStay`): Review reads its patch and what its threads are placed by apart, and the second
  answer dropped the first one's place.
- Limits: for up to 200 ms after a file changed, while the place is measured, a press on a line of the old drawing is taken with the new text;
  in Review a thread can stand under a neighbouring line until its second read answers.
- Limits: Review, Git graph and the Changes form of Files draw a very long line from its start.

## Tried in the real window (2026-12-31)

- Delete, a clean worktree: the box offers "Also remove its worktree and branch clean"; ticked, both are gone.
- Delete, two files not committed: "Its worktree stays: 2 files are not committed." No box.
- Delete, two commits not merged: "2 commits of branch fix are not merged, so the branch stays."; ticked, the worktree is gone and the branch is there.
- Changes, scrolled to line 141 of a file of 420 lines, twelve lines written above by another program: no row moved, only the numbers changed.
- Files: 5 MB whole, 61 MB in 16 parts, one line of 1.4 MB; Changes: 1.2 MB with one click. The icons have no black square.
- Not tried: the clock fix in a Linux container, macOS.

# Asked during the run: corners, texts that explain, the editor

- **Black corners.** A view is a window of its own over the shell, so a rounded card over it showed the black behind. The host now cuts the
  hole with the card's own round corners (`window.rs` `Cut`). Every overlay goes through it. Not on macOS yet: in the bucket.
- **Texts that explain a screen are gone** ("Press + beside a line..."). What stays: a failure with its fix, a warning before a loss, a limit
  that matters now, the short state of an empty pane.
- **A short file fills its pane** (`DiffStay`), so the sideways bar is at the bottom. In a long file it is still at the end of the file.
- **The strip beside a comment** was the toolkit's own background; it is the pane's now.
- **"The comment box did not open"** came after 30 s of writing: every call had a time limit, also those that wait for a person. Calls that ask
  the person something have none.
- **Files' tree took 30 s** in a repository with large ignored folders: git listed every ignored file, one by one. It now names the folder only
  (`--ignored=matching`). Measured here: 30.3 to 34.6 s before, 0.28 to 0.43 s after, the same 173 lines.
- **The app's question to an agent** read a list of messages as no answer; it takes the last one. Tried with the real agent: 4 answers, 2.1 to 4.6 s.

Seen in the real window (2026-12-31): a one-line file fills its pane in Changes form, the wheel works on the empty part and the bar is at the
bottom; the numbers' strip has the pane's colour in the light and the dark theme; the comment box has round corners, moves no line of code and is
still open after 35 s. The review found two faults in these fixes, both corrected: `--untracked-files=normal` is said (git refuses
`--ignored=matching` when the person's config hides untracked files), and sending to an agent waits for the person's answer too.

Whole suites (B12, 2026-12-31): app 430, desktop 959, node 194, cli 564, cli-core 282, transport 113, proto 126, platform 25, skills 31,
claude-code 54; vitest 485. Build of the desktop tests 4 min 55 s, their run 6 min 32 s. Corrected at the end and run again: a dialog's own frame has round corners
too (the hole it cuts in a view was square), its test; five files of command-line tests used the real home of the person who runs them
when they named none, now each has its own; the test of the lsp extension names `symbols`. Left out: clippy on test code (not in CI) has
older findings; Linux and Mac code was not compiled here.

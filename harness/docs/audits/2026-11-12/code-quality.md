# Code quality: correctness and data safety · audit 2026-11-12

Where the code does the wrong thing, or loses something without saying so. Structure and tests are in
[codebase.md](codebase.md). Numbers: [baselines-and-method.md](baselines-and-method.md).

**Verdict.** The code is careful where it was looked at hardest: no `todo!`, `unsafe` in one crate, errors that
name a fix. Two built-in tools are wrong in ways a person hits on a real project, and three places drop an error
that costs data.

## Items to work on

- [x] **76 · `edit` corrupts a file that is not valid UTF-8** · P1 · plan 52 C3
  - Where: `harness/extensions/crates/orrery-ext-tools-builtin/src/files.rs:156` (`String::from_utf8_lossy`),
    `:178` (writes the whole file back). `write` checks strictly at `:65`.
  - Proof (M): a Latin-1 file `63 61 66 e9 20 6f 6c 64 0a`; `builtin.edit` of `old` to `new` reports "replaced 1
    occurrence(s)" and leaves `63 61 66 ef bf bd 20 6e 65 77 0a`. The `é` byte is gone.
  - Fix: `String::from_utf8`, and refuse the edit when it fails.
  - Check: the same file is byte-identical after a refused edit.

- [x] **77 · `grep` and `glob` search the wrong files and say nothing when cut short** · P1 · plan 52 C4
  - Where: `orrery-ext-tools-builtin/src/search.rs:54-62` (`listing.truncated` unused), `:109`
    (`line.contains(&pattern)`), `:73-76` (`max_matches` from the model, no ceiling);
    `orrery-harness/src/broker.rs:591` (stops after 4 × 20,000 entries examined).
  - Proof (M): a literal search lists `node_modules/dep/x.js` before `src/a.txt`. The pattern `wor.d` does not match
    `hello world`. Every match line carries the absolute path, about 150 characters here.
  - Read: no ignore handling anywhere in the walk, so `.git`, `target` and `node_modules` use up the entry cap
    before the source is reached.
  - Fix: honour `.gitignore` and skip `.git`; say "literal text" in the schema or take a regex; print a line when
    the walk was cut; print paths relative to the workspace; give `max_matches` a ceiling.
  - Check: `src/a.txt` is found, `node_modules/dep/x.js` is not, and the result holds no absolute path.

- [x] **97 · Three places drop an error that loses data** · P2 · plan 52 F7
  - Read:
    - `orrery-config/src/journal.rs:88-92`, `:109-111`: a journal that fails to parse reads as empty and is then
      overwritten; the write error is dropped.
    - `orrery-ext-session-sqlite/src/writer.rs:566-572`: `.ok()` turns any SQLite error into "no holder", so a
      claim can take a live session.
    - `orrery-cli/src/cmd/run.rs:113-119`: `fail` exits the process inside the runtime, after the run was spawned,
      past the flush and the task cleanup.
  - Fix: return the error in each; exit after the cleanup lines.

- [x] **99 · Tool dispatch and MCP** · P2 · plan 52 F9
  - Read: `orrery-tools/src/dispatch.rs:433` compiles the JSON schema on every call;
    `orrery-mcp/src/health.rs:413` connects with no timeout while the call at `:435` has one.
  - Fix: compile once at registration; put the connect under the same timeout.

Related, in other files: the append-only input and its Ctrl chords ([ui-ux.md](ui-ux.md), item 73); the resize and
wide-character handling (item 95); the first-run Ctrl+C ([threads-and-async.md](threads-and-async.md), item 96).

## What is good already

- No `todo!` or `unimplemented!` in the harness (a sweep in the first session; not re-run).
- `unsafe` only in `orrery-platform`; 64 files forbid it (M).
- Malformed tool JSON from a model becomes a failed result, never a panic (reviewed, not re-read:
  `orrery-provider/src/accumulate.rs:120-137`).
- Errors name the next step. M, four examples: the missing provider names `orrery install …`; the untrusted folder
  names `orrery trust grant <path>`; the failed `--link` names the fallback; the cut-off answer says to ask it to
  continue.
- `write` refuses bytes it cannot read as text (`files.rs:65`), which is what `edit` should do too.

## Not checked

- `orrery-cli`'s node, cloud and handoff files; Cloud; the relay; the runner.
- Panics reachable from extension input, beyond the lines listed. A count of `.expect(` in `orrery-cli` (447 by
  grep) includes test modules and was dropped as proof of nothing.
- The earlier audit's fixed items in [`TODO.md`](../../../../TODO.md): not re-verified.

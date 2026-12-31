# The desktop app's tests build once

Item: `Fmybnc0l0bn3o` (P1, user, 2026-12-31). Paths are under `harness/` unless they start with `product/`, `.claude/`,
`.github/` or `scripts/`. Code was read on 2026-12-31 in the worktree `improvements`, with run 31 uncommitted in it.
**Nothing was built and no test was run.** Times come from the file dates in the shared target folder. What is estimated says so.
A second agent attacked it on 2026-12-31 by reading the code and nsh 0.6.1 (nothing built). What it changed is marked **[R]**.

## [R] Verdict of the review

- **Build step 1 now, with R1 to R4. Step 2 after it, kept only if the measures of §8 say so.** Step 1 alone takes a screen change from minutes to nothing,
  with about 8 files. Step 2 helps only a build of all the tests: about 30 s on a quiet machine (56 programs in 58 s in the night, against about 27 s for `it`),
  minutes on a busy one. It makes "change one test file, run it" slower: 4 to 16 s becomes about 27 s.
- **R1. The `touch` lines of the skill were also what rebuilt the Rust code of this checkout.** Taking them out lets the program of another worktree pass for this one.
  The program now refuses to run in a checkout that did not build it (§3), and the skill keeps a `touch`, of the Rust files.
- **R2. A lane without step 1 would test old screens in silence.** The new build script no longer watches `ui`, cargo keeps that answer for every worktree, and the lane's library
  still finds the old `shell.rs`. The new script deletes that file, and step 1 goes into every lane at once (§3, §7).
- **R3. Nothing would test the embedded screens any more.** CI is started by hand and builds debug; the desktop release runs no test, and its smoke run only sees that the program stays up.
  `ORRERY_EMBED_SCREENS=1` embeds them in a debug build (§3).
- **R4. A file saved broken under `--dev` would end the app.** `sdk_modules()` falls back to the built-in screens; in a debug build that would be a panic, kept for the life of the program (§3).

## For the review: look here first

1. **Two steps carry the gain.** Debug builds read the screens from disk, then 74 of 77 desktop test files become one program.
2. **The test files do not move.** One new file, `tests/it.rs`, lists them. The bucket says `tests/it/main.rs`; that would move 74 files
   while `loop-b` has about 30 of them changed, and `git apply --3way` does not follow a move. The result is the same program, `it`.
3. **orrery-cli stays as it is.** Its test programs are 1 MB, not 70: all 79 built in 68 s. orrery-app stays too, for now (§4).
4. **The linker and the profile are already right.** Nothing there is a sure gain that is worth a full rebuild (§5).
5. **Your own `~/.cargo/config.toml` says `jobs = 2`.** Every cargo call without `-j` builds two at a time,
   `pnpm desktop:dev` among them. Yours to change (§6).
6. **`debug/incremental` holds 130.6 GB**, 46.6 GB of it for desktop test programs. Step 5 frees it, with your yes.

## 1. Problem

A change to one screen rebuilds the app's library and links every desktop test program again. Done means:

- a `.ts` or `.tsx` change compiles no Rust and links nothing;
- a Rust change in the app links 4 desktop test programs, not 77;
- all 871 desktop tests are there, each run by its name;
- a release holds its screens inside, as today;
- one target folder, no new dependency.

## 2. Evidence

| What | Measured | From |
|---|---|---|
| All desktop test programs, today 15:50 | 77 in 271 s, 15.7 s each, 4.5 at once | dates of `.d` and `.exe` in `target/debug/deps` |
| The same, today 00:20 and 01:46 | 56 and 60 in 58 to 60 s, 4.2 s each, 4.2 at once | same |
| The same, today 08:14 | 60 in 105 s, 7.8 s each | same |
| orrery-cli's, today 16:11 | 79 in 68 s, 3.7 s each, about 1 MB | same |
| orrery-app's, today 15:47 | 12 in 42 s, 14.2 s each | same |
| One desktop program | 68 MB, and a 35 MB `.pdb` | file sizes |
| Writing the `.pdb` | 0.6 s a program in the night, 1.3 s at 15:50 | `.pdb` date less `.exe` date |
| The proxy for one big test program | `orrery_app`'s unit tests: 34,017 lines, 122 MB, 24 s + 3 s for the `.pdb`, others building beside it | same |
| Desktop tests | 31,357 lines, 871 tests, 77 files | `wc`, `grep` |
| Compiling every screen | 0.11 to 0.25 s for `app/ui`; under 0.57 s for `desktop/ui`, which includes the icon's `rc.exe` | `invoked.timestamp` to `out/shell.rs`, compiler at opt-level 3 |
| Screens | 115 files, 1.6 MB | file sizes |
| Disk | `deps` 59.7 GB, of which 28 GB desktop test programs; `incremental` 130.6 GB in 4,493 folders | file sizes |
| Machine | i7-12700H, 6 fast cores (12 threads) + 8 slow, 32 GB, Windows plan "Balanced", Defender on | WMI |

**The same work took 1.0 s a program in the night and 3.5 s at 15:50**, with as many at once. The state of the machine
moves the time by more than any flag below. So §7 measures in pairs on a quiet machine, and no number here from one run proves a flag.

Limits of these numbers: a file keeps only its last date, so an older build shows only the programs that were not built again.

Two facts of cargo decide step 1 (cargo 1.97.0, read in its source):

- The name hash of a workspace crate uses its path **inside** the workspace (`SourceId::stable_hash`), so every worktree writes the same files.
- Cargo compares dates, and it drops `CARGO_MANIFEST_DIR` from what makes a crate stale (`fingerprint/dep_info.rs`, the `retain`:
  only the `CARGO_PKG_*` keys, `[env]` keys and `CARGO` are kept). So `env!("CARGO_MANIFEST_DIR")` can name another worktree, silently.

At run time `cargo test` and `cargo run` set `CARGO_MANIFEST_DIR` to the package they run, and the current folder with it
(`compilation.rs`; [environment variables](https://doc.rust-lang.org/cargo/reference/environment-variables.html)).

## 3. Step 1: screens from disk in a debug build

### Options

1 to 5; "undo" is how easy it is to go back.

| Option | Solves | Fits | Speed | Simple | Undo | Sum |
|---|---|---|---|---|---|---|
| A. Only the tests call `shell_from(repo)`; build.rs unchanged | 2: build.rs still watches `ui`, so all is linked again | 5 | 2 | 5 | 5 | 19 |
| **B. A debug build embeds nothing and watches nothing; the library reads the checkout, once per program** | 5 | 5 | 5 | 4 | 5 | **24** |
| C. B, plus a cache of the compiled screens on disk | 5 | 3 | 5 | 2 | 4 | 19 |

**Decision: B.** C saves under a second once per program, and adds a file to invalidate between worktrees.

What we give up: a debug program needs a checkout beside it. The library then has one path for a release and one for a debug build.

### Where the checkout is

`bundles::checkout()` takes the first folder, or parent of it, that holds `harness/clients/desktop/ui`:

1. the one `--dev` gave (`DEV_UI`);
2. `CARGO_MANIFEST_DIR` **read at run time**;
3. the current folder.

Never **use** a path baked in at compile time: with one target folder it can name another worktree, and the wrong screens would show with no word about it.

**[R] Compare it instead.** `checkout(built: &str)` takes the caller's own `env!("CARGO_MANIFEST_DIR")`. In cases 2 and 3, when that folder is not in the checkout found (both canonical),
it refuses: `this program was built in <A> and runs in <B>: touch harness/clients/app/src/lib.rs, harness/clients/desktop/src/lib.rs and harness/clients/desktop/tests/it.rs in <B>, then build again`.
Three callers, one per crate whose code can be the other worktree's: `bundles.rs`, the desktop's `lib.rs`, and the tests' `here()`. Case 1 is not compared.
Limit: the crates below them (`orrery-config`, `orrery-policy`…) are not covered; touch those a lane changed.

| Case | What happens |
|---|---|
| `cargo test`, `cargo run` | 2: always the worktree that ran it |
| A test program started by hand from the repo | 3 |
| `pnpm desktop:dev` (a copy in `%TEMP%` with `--dev`) | 1, as today |
| A debug exe copied elsewhere, no `--dev`; or Windows starts it from a notification | It does not open. It says: `this debug build reads its screens from an Orrery checkout and found none: start it in the checkout, or give --dev <checkout>` |
| Several worktrees, one target | Each program reads its own worktree's screens |
| A screen that does not compile | The build passes; each test that needs it fails with the file and the code frame |
| **[R]** A file of `app/ui` saved broken under `--dev`, then a view loads | The view says the error, as for a broken file of its own; the app goes on |
| **[R]** `desktop-package.mjs --profile debug` (the setup of `docs/manual-testing.md`) | It builds with `ORRERY_EMBED_SCREENS=1`; without that the installed copy does not open |
| A screen saved while tests run | A program reads the screens once, at its first need, and keeps them |
| A release (`PROFILE=release`, so also `cargo test --release`) | Embedded and watched, as today. build.rs stops if it finds no screen |

**Security.** A debug build now runs the screens of the folder it is started in, with the shell's rights. Only our own builds are
debug builds. A release passes a list that is never empty, so it never looks on the disk. A test holds that rule.

### Edits

1. `clients/app/build.rs` and `clients/desktop/build.rs`
   - Always print `cargo:rerun-if-changed=build.rs`. Without any such line cargo watches the whole package
     ([build scripts](https://doc.rust-lang.org/cargo/reference/build-scripts.html#rerun-if-changed)).
   - `PROFILE` is `release`, **[R]** or `ORRERY_EMBED_SCREENS` is set: print `rerun-if-changed=ui`, compile, `assert!(!modules.is_empty())`. Else `modules` is an empty list.
     Always print `cargo:rerun-if-env-changed=ORRERY_EMBED_SCREENS`.
   - **Write `screens.rs`, not `shell.rs`.** An older checkout shares this folder. With the same name its library could take our empty list and
     open an empty window. With a new name both files stay side by side.
   - **[R] Delete `shell.rs` from `OUT_DIR`.** Else an older checkout keeps the last one: its `ui` is watched no more (the kept answer of the script says `build.rs` only),
     so it tests old screens and passes. Without the file its build stops on that line.
   - The desktop's icon step stays in both builds.
2. `clients/app/src/bundles.rs`
   - `include!` takes `screens.rs`. `SHELL` becomes private.
   - Add `pub type Modules = &'static [(&'static str, &'static str)];`, `pub fn checkout(built: &str) -> Result<PathBuf, String>` over a private
     `find_checkout(from: impl Iterator<Item = PathBuf>)`, and:

     ```rust
     /// `built`, or in a debug build, where nothing is built in, the checkout's `ui` compiled now.
     /// The caller keeps the answer in a static: the text lives as long as the program, as the built-in one does.
     pub fn screens(built: Modules, ui: &str) -> Result<Modules, String>
     ```

     It leaks the compiled text once per folder (about 2 MB in all), so `shell_modules()`, `ui_module()` and `shell_module()` keep their types.
   - `try_shell_modules() -> Result<Modules, String>` keeps it in a `LazyLock`; `shell_modules()` is that, or a panic with the reason, for tests only.
     **[R]** `shell_module`, `sdk_modules` and `tree` use `try_shell_modules()?` and return its error through `view()`: no panic in the running app.
   - Pass `SHELL` to `screens` and test `built.is_empty()` there: `SHELL.is_empty()` on the constant itself trips clippy's `const_is_empty`.
3. `clients/desktop/src/lib.rs`
   - `include!` takes `screens.rs`. `try_shell() -> Result<Bundle, String>` builds the bundle from both lists; `shell()` is
     `try_shell()` or a panic with the reason, for the tests.
   - In `look`, `Look::new(APP_ID, Arc::new(try_shell))`. `window.rs` already prints that error and ends with a failure.
   - **[R]** With `dev`, call `try_shell_modules()` once after `dev_ui`: the copy the views fall back to is then the one of the start, as the built-in one was. It costs one more compile at the start.
4. `clients/app/tests/catalog.rs`: `bundles::SHELL` becomes `bundles::shell_modules()` (two places).
5. `clients/app/tests/chords.rs` (`include_str!("../../desktop/ui/keys.ts")`) and `clients/desktop/tests/winbuttons.rs`
   (`include_str!("../ui/winbuttons.tsx")`): read the file at run time from `checkout()`. An `include_str!` still builds again on that file.
6. `clients/desktop/tests/shell.rs`: `dev_compiles_the_shell_from_a_checkout` takes `checkout()`, not `env!`.
7. `.claude/skills/orrery-builder/SKILL.md`, "Runs overlap": **[R]** the `touch` of both `ui` folders before each test run becomes
   a `touch` of the two `src/lib.rs` (and `tests/it.rs` after step 2), only when the last build was another checkout's. Without it cargo takes the other one's Rust (§9).
8. `docs/manual-testing.md`: "Without `--dev` a view gets the components built into the app" holds for a release; say what a debug build does and its limit.
   **[R]** The paragraph on `--profile debug --no-build` too: the debug build it packs must have been made with `ORRERY_EMBED_SCREENS=1`.
9. **[R]** `scripts/release/desktop-package.mjs`: a debug build gets `ORRERY_EMBED_SCREENS=1` in its environment. `.github/workflows/test.yml` (the `harness` job) and the test step
   of `scripts/release/local-harness.mjs` set it too: their tests stay on embedded screens, as today (the second has its own target folder).
10. **[R]** `.claude/skills/desktop-release/SKILL.md`, before the tag: `ORRERY_EMBED_SCREENS=1 cargo test -p orrery-desktop --test it -j 6 -- shell::` (`--test shell` before step 2).
    In the shared folder it costs one rebuild there and one back.

`shell_from`, `stamp` and `--dev` do not change. Decision 0141 §2 ("bundled at build time and embedded") stays true of what ships.

### New tests

- `bundles.rs`: `a_folder_with_no_checkout_above_it_is_refused_with_the_fix`; `built_in_screens_are_taken_as_they_are` (a one-entry list with a `ui` that
  does not exist gives the list back); **[R]** `a_program_built_in_another_checkout_is_refused_with_the_fix`.
- **[R]** `desktop/tests/shell.rs`: `the_screens_are_built_in_only_when_asked`: both lists are full in a release or with `ORRERY_EMBED_SCREENS` set, else empty. The other tests of the file then
  open the embedded ones. (It replaces `a_debug_build_holds_no_screens`, which would fail in CI.)
- **[R]** `views.rs`: a view loaded while the kit does not compile gives an error, not a panic.

## 4. Step 2: one desktop test program

### Options

| Option | Solves | Fits | Speed | Simple | Undo | Sum |
|---|---|---|---|---|---|---|
| A. Move the files to `tests/it/`, `main.rs` lists them | 5 | 2: breaks the patches of `loop-b`, and paths named in decisions | 5 | 3 | 3 | 18 |
| **B. The files stay; `tests/it.rs` lists them; `autotests = false`** | 5 | 5 | 5 | 5 | 5 | **25** |
| C. Four programs by subject | 4 | 4 | 4 | 3 | 4 | 19 |

**Decision: B.** A crate's root file looks for its modules beside itself, so `tests/it.rs` with `mod keys;` takes `tests/keys.rs`: no `#[path]`.
Cargo's own book gives this advice for many test files ([integration tests](https://doc.rust-lang.org/cargo/reference/cargo-targets.html#integration-tests)).
C is the way back if one program compiles too slowly (§8).

### What was checked for desktop

| Risk | Found |
|---|---|
| Variables, current folder, panic hook | No test sets one |
| Statics of the app | Only the error log is written by a test (`feedback.rs`). The trust list and the view cache are kept by folder, and each folder is unique |
| Temp folders | 17 names, each with its own prefix and the process id |
| `common/sessions.rs` | 17 files each load it as `mod store`. **17 copies in one program would each count from 0 and share folders** (`orrery-desktop-hostfile-<pid>-0`). It must become one module |
| Ports | All ask for port 0 |
| `CARGO_BIN_EXE_*`, insta | None in the desktop's tests |
| Names | The 74 file names are 74 modules; none is a dependency's name |
| rustls | Each copy ignores "already installed" |
| **[R]** nsh 0.6.1, one process | Each file already runs its tests on threads of one process, so nothing new in kind. `Headless` takes no lock (0.8.1 has one, `FAKES_IN_USE`: look again at that upgrade), each engine has its own thread of 8 MB, joined at drop |
| **[R]** `fonts::register`, `log::init` | One per process; no test calls either |
| **[R]** Memory over 950 tests | **Not known**: read only. §8 has a limit |

### Files that stay apart

| File | Why |
|---|---|
| `feedback.rs` | Its error report must hold only its own lines: `log::keep_errors` is one per process, and any other test that logs would be in it |
| `update.rs`, `update_e2e.rs` | Each compiles `src/update.rs` with that file's own tests. In one process both copies use the same folder (`orrery-update-<name>-<pid>`) at once. They hold no screen engine: `update_e2e` is 11 MB |

### Edits

1. `clients/desktop/Cargo.toml`: `autotests = false` under `[package]`, then four `[[test]]` with `name = "it"`, `"feedback"`, `"update"`, `"update_e2e"`.
   Their paths are the default `tests/<name>.rs`.
2. New `clients/desktop/tests/it.rs`: `mod common;`, 74 `mod` lines in order of the alphabet, and one test,
   `every_test_file_is_in_a_program`: each `tests/*.rs` on the disk is a `mod` line here or a `[[test]]` of `Cargo.toml`; the failure names the file and the line to add.
   With `autotests = false` a new file would otherwise never run. `loop-c` already has one (`extension_asks.rs`).
3. The 69 joined files with `mod common;`: that line becomes `use crate::common;`. Every `use common::*;` below it stays.
4. The 17 files with `#[path = "common/sessions.rs"] mod store;`: those two lines become `use crate::common::sessions as store;`.
   `common/mod.rs` gets `pub mod sessions;`.
   (`delete_worktree`, `folder_lines`, `folders`, `goto`, `lifecycle`, `menu`, `menus`, `named_menus`, `new_session_folder`, `orrery_session`,
   `places`, `rail`, `session_actions`, `session_create_remove`, `session_lines`, `sessions_rail`, `written_lines`)
5. `common/mod.rs` gets `pub fn here() -> PathBuf`: `checkout(env!("CARGO_MANIFEST_DIR"))` and `harness/clients/desktop`; **[R]** `start_with` calls it, so every test of the shell compares. The 19 `env!("CARGO_MANIFEST_DIR")` of the tests become
   `here()`; the three `const FIXTURES` (`ext_panes`, `file_viewers`, `named_menus`) become a function. `files_large`, `files_unsaved`, `git_graph`
   and `markdown`, which have no `mod common`, call `crate::common::here()`.
6. `docs/manual-testing.md` (the paragraph with `--test <file>`): the commands below. **[R]** And `extensions/views/files/README.md`, lines 114 to 120: four commands
   (`files_changes`, `files_unsaved`, `files_large`, `file_comments`). No other live page, skill, checklist, script or `CLAUDE.md` names a desktop test program (`git grep`); old plans stay as written.

`feedback.rs`, `update.rs`, `update_e2e.rs` and `asks_wait.rs` do not change.

### Running

```sh
cargo test -p orrery-desktop --test it -j 6 -- --test-threads 6 keys::              # one file
cargo test -p orrery-desktop --test it -j 6 -- --exact keys::<test>                 # one test
cargo test -p orrery-desktop --test it --test feedback --test update --test update_e2e -j 6 -- --test-threads 6
```

The filter is a part of the name: `tabs::` also runs `view_tabs::`, `rail::` also `sessions_rail::`. **[R]** A name with a typing mistake runs 0 tests and passes, where `--test` refused it: read the count.

### orrery-app and orrery-cli

**orrery-app: not now.** Six of its 12 files cannot join, so it goes from 12 programs to 7: about 5 to 15 s of a full sweep, nothing for one file. Look again after step 2.

| Stays apart | Why |
|---|---|
| `agent_ask`, `orrery_session`, `session_calls`, `view_state` | Each sets `ORRERY_HOME` to a home of its own; `agent_ask` also takes the one log file |
| `config_start` | It calls `orrery_app::start`, which sets `ORRERY_HOME` |
| `relay_machines` | `ORRERY_HARNESS_BIN` and the list of machines are one per process |

Free to join: `catalog`, `chords`, `places`, `surfaces`, `views`, `wasm_views`.

**orrery-cli: no.** No file sets a variable or the current folder: its tests start the real `orrery` as another process. So nothing forbids it, and the gain is small:
a program is 1 MB and builds in 3.7 s. One program of 34,878 lines would save perhaps 40 s of a full sweep and make one file cost about 25 s instead of 4.
It also has traps: `.github/workflows/test.yml` runs 11 tests by `--exact` name, which would need their module in front and would otherwise pass with 0 tests run;
`children` and `cloud`, `handoff_two_nodes` are switched whole by `#![cfg(...)]`; `real_claude` loads a `#[path]` module of another crate.
What costs there is linking `orrery.exe` (94 MB), which no test layout changes.

## 5. Step 3: linker and profile, no change

`.cargo/config.toml` sets `linker = "rust-lld"`. The root `Cargo.toml` sets `debug = false` for all, dependencies at opt-level 1, build scripts at 3.

| Setting | On Windows (MSVC) | Decision |
|---|---|---|
| `rust-lld` | In use. The compiler ships it ([codegen options, linker flavor](https://doc.rust-lang.org/rustc/codegen-options/index.html#linker-flavor)) | Keep |
| `debug = 0` | In use, below what cargo advises, `line-tables-only` ([build performance](https://doc.rust-lang.org/cargo/guide/build-performance.html)) | Keep |
| `split-debuginfo` | Only `packed` exists here, and it is the default ([codegen options](https://doc.rust-lang.org/rustc/codegen-options/index.html#split-debuginfo)) | Nothing to set |
| `strip` | Does nothing for the `.pdb` since 1.79 ([strip](https://doc.rust-lang.org/rustc/codegen-options/index.html#strip)): `MsvcLinker::debuginfo` ignores it and always passes `/DEBUG` | Nothing to set |
| `-C link-arg=/DEBUG:NONE` | The only way to have no `.pdb`; user arguments come after rustc's, and lld takes the last word. Saves 0.6 to 1.3 s and 35 MB a program: 10 to 22 s of a 77-program build at 4.5 at once, about 1 s after step 2 | **No**: new `rustflags` build everything again, worktrees without them keep a second set in the shared folder, and a panic's trace loses its names |
| `incremental` | On for our crates by default ([profiles](https://doc.rust-lang.org/cargo/reference/profiles.html#incremental)); costs 130 GB here | Keep: it is what makes the second build of `it` cheaper. Free the old folders (step 5) |
| Dependencies at opt-level 2 or 3 | Faster tests, slower first build, no change to a link | Only `nsh-bundler` or `oxc`, only if screens take over 2 s (§7) |
| Cranelift, parallel front end | Nightly only | No |

A sure gain on Windows is one that is already taken: lld and no debug info. The next sure one is fewer links, which is step 2.

Not decided here: Defender scans these files, and its exclusions can be read only as administrator. Excluding the target folder is the user's choice.

## 6. Step 4: how many jobs

Cargo's `-j` is how many compilers run at once; a compiler asks the same pool for its own threads
([jobserver](https://doc.rust-lang.org/cargo/reference/build-scripts.html#jobserver)). lld does not ask: it uses all the threads it may.
So `-j 6` on 6 cores already puts some work on the second thread of each core. **Keep `-j 6` until the test below says otherwise.**

After step 2, so that one build is short. Quiet machine, plugged in, no other agent building. About 4 to 5 minutes:

```powershell
(Get-Process -Id $PID).ProcessorAffinity = 0xFFF          # the 12 threads of the 6 fast cores; cargo inherits it
$tests = '--test','it','--test','feedback','--test','update','--test','update_e2e'
function Build($jobs, $file, $what) {
  $busy = (Get-CimInstance Win32_PerfFormattedData_PerfOS_Processor -Filter "Name='_Total'").PercentProcessorTime
  (Get-Item $file).LastWriteTime = Get-Date
  $t = Measure-Command { cargo test -p orrery-desktop @tests --no-run -j $jobs *> $env:TEMP\build.log }
  $free = [int]((Get-CimInstance Win32_OperatingSystem).FreePhysicalMemory / 1MB)
  '{0} -j {1}: {2:n1} s, exit {3}, busy before {4}%, free {5} GB' -f $what, $jobs, $t.TotalSeconds, $LASTEXITCODE, $busy, $free
}
$lib = 'harness/clients/desktop/src/lib.rs'
Build 6 $lib warm                                          # thrown away
foreach ($j in 6, 12, 12, 6) { Build $j $lib pair }        # there and back: a warming machine hurts both the same
```

`-j` is not part of what cargo compares, so changing it builds nothing again. **12 wins only if** both its times beat both times of 6, by 10 % or more, with 4 GB free.
A run that starts with the machine over 15 % busy is done again. If the two times of one setting differ by more than 10 %, the answer is "no difference seen": keep 6.

`~/.cargo/config.toml` says `jobs = 2` for this user. Suggested, theirs to do: `"CARGO_BUILD_JOBS": "6"` beside `CARGO_TARGET_DIR` in
`.claude/settings.local.json`, or a 6 in that file. Not in the repo's `.cargo/config.toml`: a CI machine has fewer cores.

## 7. Order and measures

Each step is its own commit, measured before and after with the same three changes, three times each, the middle time kept.

Before step 2 `$tests` is every file: `$tests = (Get-ChildItem harness/clients/desktop/tests/*.rs).BaseName | % { "--test", $_ }`. For T it is that one program.

| Change | How | Shows |
|---|---|---|
| S, a screen | `Build 6 harness/clients/desktop/ui/keys.ts S` | step 1 |
| R, the app's Rust | `Build 6 harness/clients/desktop/src/lib.rs R` | step 2 |
| T, one test file | touch `tests/keys.rs`; before: `--test keys`, after: `--test it` | what step 2 costs |

| Step | Do | Depends on |
|---|---|---|
| 0 | Before run 31's code is changed again: S, R (one time each is enough at 5 minutes), T; `cargo test … -- --list` of all desktop programs, sorted, kept | run 31 committed |
| 1 | §3. Then S, and the time of one test that starts the shell, first and second run | 0 |
| 2 | §4. Then R, T, `--list` again | 1. Before `loop-b` is brought in, or right after: either works, since no file moves |
| 3 | Nothing (§5) | |
| 4 | §6 | 2 |
| 5 | With the user's yes and no other build running: `cargo clean -p orrery-desktop` (every old test program and incremental folder of the crate), then the `disk-purge` skill for the rest | 2 |

**[R] Lanes.** `loop-b`, `loop-c` and `loop-d` get step 1's patch in the same hour, before any of them is built again (R2). For step 2, `loop-b` changes 38 files under `tests/`,
and one of them (`settings_updates.rs`) at the lines step 2 changes, so either order holds. Its new files (`accounts`, `search_view`, `settings_variables`) and `loop-c`'s (`extension_asks`)
need their header, `env!` and `mod` line changed by hand; no merge does it. `loop-c` and `loop-d` change `desktop/src/lib.rs` in other lines.

Steps 1 and 2 go in one run: between them each of 77 programs compiles the screens for itself, which adds about 1 to 2 minutes to a full sweep.

Tests to run at the end: `it`, `feedback`, `update`, `update_e2e`, `orrery-app`'s `bundles::`, `--test catalog`, `--test chords`. And by hand:
`pnpm desktop:dev` reloads on a save; the exe started from the repo opens; the exe started from `C:\` says what to do;
`cargo build --release -p orrery-desktop -j 6` (once) and that exe opens from `C:\`.

## 8. Targets

| | Now | Target | Stop and think if |
|---|---|---|---|
| S | 293 s (4 min 53) | under 5 s, 0 crates compiled | any `Compiling` line |
| Screens compiled at the first test | in build.rs, under 1 s | under 2 s, once per program | over 2 s: `[profile.dev.package.nsh-bundler] opt-level = 3`, measure again |
| R, desktop programs | 271 s, 77 programs | under 60 s, 4 programs (estimate: 27 s for `it` by the proxy, plus the library and the small ones) | over 90 s |
| T, one test file | 4 to 16 s | **[R]** about 27 s by the proxy of §2, less if incremental helps (the 20 s written here had no source) | over 30 s: option C, split `it` in two: tests of the shell, tests of an extension's view |
| **[R]** Peak memory of `it`, 6 threads | not measured | under 2 GB, flat over the run | over 4 GB or growing: option C |
| Tests listed | 871 | 871 + the new ones, the same names after `<file>::` | one missing |
| Disk of one set of desktop test programs | about 8 GB | under 0.6 GB | |

**What gets slower:** a change to one test file compiles 31,000 lines of tests instead of 400. That is T, and the reason for the split rule.

## 9. When something fails

| What | Then |
|---|---|
| Two worktrees, same target | Screens are right in each. **The Rust code can still be the other's**: cargo compares dates, not text. **[R]** For the app, the desktop and their tests the program refuses and says what to touch (§3) |
| An older checkout builds beside a new one | **[R]** The older one stops on the missing `shell.rs`: bring step 1 into it, or touch its `build.rs`. If `screens.rs` is missing: touch that crate's `build.rs` |
| One test ends the process (overflow, abort) | The rest of `it` does not run. **[R]** The names printed are of finished tests, never of the one that ended it: run again with `--test-threads 1`, which prints a name before its test, then `--skip` it for the rest |
| One test hangs | It holds one of 6 threads. libtest names a test after 60 s |
| A test that needs a quiet machine is now beside others | `--test-threads 6`; if it still fails, it gets a `[[test]]` of its own, with its reason in `Cargo.toml` |
| A lane adds a file to `tests/` | `every_test_file_is_in_a_program` fails and says the line to add |
| A lane still has `mod common;` in a file | Compile error at that line (no `keys/common.rs`): change it to `use crate::common;` |
| CI | It runs all test programs of each crate, by no name for desktop. **[R]** One change: `ORRERY_EMBED_SCREENS` (§3, edit 9) |
| Interrupted build | As today: cargo builds that program again |

## 10. Impact

- **Files:** 2 build scripts, 2 library files, 2 app tests, **[R]** 2 release scripts, 1 workflow, 2 skills, 1 README, 74 desktop test files (one to four lines each), 1 new file, 1 `Cargo.toml`, 2 notes.
- **People:** nothing changes in a release. No screen, key, config key or public page changes: no mockup, clip or docs-site page.
- **Those who build Orrery:** a debug app needs its checkout; `--test keys` becomes `--test it -- keys::`.
- **Decisions and invariants:** none broken. 0141 §2 describes the shipped app and stays true; the limit of a debug build goes in `docs/manual-testing.md`.

## 11. Way back

- Step 1: revert its commit. The build scripts compile the screens again at the next build; no data is involved.
- Step 2: delete `tests/it.rs`, `autotests` and the `[[test]]`s; put `mod common;` back in 69 files and the two lines in 17. A revert does it, since no file moved.
- To hold a debug build with its screens inside, once: `cargo build --release`.

## 12. Results (run 32, 2026-12-31)

Same machine, fast cores. Before: one run with 6 jobs, repeated once. After: 10 jobs, the user's choice.

| | Before, 6 jobs | Before, 12 jobs | After, 10 jobs |
|---|---|---|---|
| S, a screen (counted as R before: it built the same) | 300 s, 358 s | 176 s | 3.8 s, 0 crates compiled |
| R, the app's Rust, all desktop tests | 300 s, 358 s | 176 s | 28.5 s |
| T, one test file | 17 s | not measured | 19.9 s, 20.6 s |
| Peak memory of `it`, 6 threads | not measured | | 365 MB, sampled every 6 s |
| Tests listed | 960 | | 962: the same names and the two new ones |

- **Step 2 stays:** R is ten times shorter, T is 3 s longer, under the 30 s of the split rule.
- **Limits of these numbers:** R changed its jobs too, so part of its gain is the jobs. The runs after were not repeated for S and R.
- **Changed while proving:** a program that finds no checkout, or another one, says so before it writes its home or starts a node (`main.rs`).
  `isKey` looks at the length first: a paste of 9.6 MB was at the 2 s a call may last, and its test failed on this machine before this change too.
- **Not done:** step 5 (freeing the old build folders) waits for the user's yes. Loading the screens from a Mac or Linux checkout was not tried.
- **Tests:** in the first whole run 814 of 815 of `it` passed (the paste, fixed). In the last one 814 of 815: `a_view_that_stops_hands_over_before_the_next_starts`
  failed once with other programs working, then passed 28 times out of 28. A stopping view has about 100 ms for its last word (nsh); it is in the bucket.
  orrery-app: all 434 passed, 5 ignored. clippy on both crates is clean; on the tests it has old remarks, which nothing checks today.
- **Review:** one agent for quality, performance and security, since nothing that ships changes but `isKey` and an earlier check at the start. Its five points are fixed.

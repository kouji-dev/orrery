# Plan 47 · macOS, and one platform layer for the harness

**Status.** Validated by the user, 2026-11-03. Being built; the release waits until all Mac work is done.
**Goal.** `orrery` works on macOS as well as on Windows and Linux, and everything that differs per
OS lives behind one trait per concern, with one implementation per OS.
**Covers.** The harness and the site. The ADE has its own plan and decisions in its repository
(`docs/plans/macos-and-the-platform-layer.md`, `docs/decisions/`); the two share no library.
**Rule.** [Decision 0110](../decisions/0110-one-platform-layer.md).

## The rule

- One crate, `orrery-platform`, at the bottom of the tree: no Orrery dependency, so `orrery-config`
  and `orrery-ext-api` can both use it.
- One trait per concern. One implementation per OS: `windows.rs`, `macos.rs`, `linux.rs`, with
  `unix.rs` for what the last two share. `pub type Os` picks the implementation at compile time, so
  it costs nothing at run time.
- No `cfg(windows|unix|target_os)` outside that crate, except in tests. `cargo xtask` refuses one.
- Text and logic are not `cfg`-gated, only system calls. A launchd plist or a path rule compiles and
  is tested on every OS.

| Trait | Owns |
|---|---|
| `Paths` | home, config and temp folders, executable names, managed config, case rules |
| `Env` | the search path, what a child inherits, what a login session is missing |
| `Processes` | spawn flags, containment, killing a tree, memory limits |
| `Terminal` | who may hold the terminal, input mode, colour default |
| `Channels` | a private local channel: listen and dial, name and length rules |
| `Shell` | which shell runs a command line, and its flag |
| `Files` | private (0600) writes, executable bits, symlinks |
| `Service` | start at login: register, unregister, the service file |
| `Stats` | a process's private memory |
| `Desktop` | open a link or folder, the machine id |
| `Target` | this machine's release triple |

A missing macOS answer is then a compile error, not a silent `None`: the cause of category 5.

## What is wrong, by cause

### 1 · Processes and the terminal

- **Root cause.** One containment rule ("every child leads its own group") was written for extensions
  and applied to the client that needs the terminal. Verified only on Windows, where groups do not exist.
- **Found.** Bare `orrery` hangs on Linux, and by the same rule on macOS (`host-rpc/src/client.rs`).
  Two containment modules (`host-rpc/src/contain.rs`, `broker/src/contain.rs`).
- **Fix.** `Processes` and `Terminal`, one module. The hang fix (step 0) moves there.

### 2 · Local channels

- **Root cause.** The recipe was copied rather than shared.
- **Found.** Listen and dial in `interactive.rs:399`, `spawn.rs:374`, `orrery-ext-sdk/src/lib.rs:183`,
  `ratatui/src/client.rs:185`, `sdk-ts/src/channel.ts:29`, `node/ext-sdk/src/pipe.mjs:10`. No check of
  the 104-byte socket path limit on macOS, about 90 used under the default `$TMPDIR`.
- **Fix.** `Channels`. A path over the limit fails with the fix (a shorter `TMPDIR`), or falls back to
  a shorter folder.

### 3 · Paths, environment, shell, files

- **Root cause.** Each crate asks the OS itself, so a fact lives in as many places as it is needed.
- **Found.** Home lookup in 6 places, private writes in 4, shell choice in 2 (`broker/src/proc.rs:94`,
  `ext-api/src/broker.rs:271`), triple in 2 (`registry/src/github.rs:151`, `cli/src/cmd/ext.rs:1897`).
  Policy matching assumes macOS is case-insensitive, which depends on the volume (`policy/src/match.rs:28`).
- **Fix.** `Paths`, `Env`, `Shell`, `Files`, `Target`. No behaviour change. The case rule stays one answer per
  OS: changing what a policy rule matches needs its own decision (open in 0110).

### 4 · Start at login

- **Root cause.** Service files are generated per OS and have never been run on macOS.
- **Found.** The launchd plist sets no `PATH`, so Homebrew tools may not be found (`node.rs:2203`), and
  it uses `launchctl load/unload -w` (`node.rs:2422`).
- **Fix.** `Service`. The plist carries the `PATH` from `Env`, and uses `launchctl bootstrap`/`bootout`.

### 5 · Numbers that differ per OS

- **Root cause.** Windows and Linux got an implementation; macOS fell through to a default.
- **Found.** No private memory on macOS (`host-rpc/src/stats.rs:110`). The memory limit is
  `Unenforced` there (`broker/src/contain.rs:202`), and the docs do not say so.
- **Fix.** `Stats` with `proc_pid_rusage`. The limit stays unenforced (macOS ignores `RLIMIT_AS`), and
  the docs and `orrery node status` say so.

### 6 · Terminals

- **Root cause.** Colour and clipboard support are guessed from the environment.
- **Found.** Truecolor in `ratatui/src/theme.rs:18`, `ratatui/src/host.rs:112` and `ink/src/theme.ts:52`.
  OSC 52 clipboard, which Terminal.app may not honour.
- **Fix.** `Terminal` for the colour default. Terminal.app is checked by hand, and what it lacks goes
  under Limits. ratatui and Ink move together (decision 0096).

### 7 · Proof

- **Root cause.** The only real-terminal scripts are ConPTY, CI is Ubuntu, and the macOS release check
  runs `--version`. So the hang shipped.
- **Found.** Also, `any_other_client_keeps_stdio_as_its_channel` fails on Linux (probably `kill -0`
  seeing an unreaped child).
- **Fix now.** Logic tests that run on every OS (the rule above), `tests/pty/bare_orrery.py` to run by
  hand on a Mac, Unix steps in the `manual-testing` checklists.
- **Parked by the user, 2026-11-03.** Docker runs and macOS on GitHub Actions.

### 8 · The site

- **Root cause.** It was written when Windows was the only ADE build.
- **Found.** `landing/dl-button.js` hardcodes Windows and "coming soon"; `landing/ade.html:433,489,508,509`;
  `design/Landing-08*`; `docs-site/start/install.md:76,90`; Ctrl-only keys in `docs-site/ade/*`.
- **Fix.** A dropdown button whose default is the visitor's platform, with the others in the list, on the
  ADE download and the harness install tabs. Browsers cannot reliably tell an Intel Mac from Apple
  silicon, so the label names the chip. Mockups first. Goes live with the first `.dmg`, never before:
  until then a Mac default would be a dead link.

## Steps

- [ ] **0 · The hang.** Fixed in `host-rpc/src/client.rs`, with a process-group test and
  `tests/pty/bare_orrery.py`. Left: that script and `checklists/macos.md` on a Mac. It has not run on Unix yet.
- [x] **1 · The crate.** `orrery-platform`, with `Target`, `Paths`, `Env`, `Shell`, `Files`; callers moved.
- [x] **2 · `Processes`, `Terminal`, `Channels`.** The two containment modules and the channel copies are one.
  Added: a node's socket is private to its user ([0111](../decisions/0111-a-node-socket-is-private-to-its-user.md)), and one a crash
  left is cleared at the next start.
- [x] **3 · `Stats`, `Service`, `Desktop`.** Real memory figures on macOS; launchd gets the `PATH` and uses
  `bootstrap`/`bootout`.
- [x] **4 · TypeScript.** `sdk-ts` re-exports `ext-sdk`'s `pipePath`. Ink's colour default stays one line
  (`ink/src/theme.ts:52`), the only OS check left outside a channel.
- [x] **5 · The check.** `cargo xtask platform-check`, in `test.yml`; `checklists/macos.md`.
- [ ] **6 · The site.** Done: dropdown, install tabs, install page, `Landing-08`/`08b`. Left: the Design canvas, and
  Cmd keys in `docs-site/ade/`, which land with the ADE's Mac work.

## Impact check

- **Levels and invariants.** None moved: the boundary, policy, consent and trust stay in the core.
- **Decisions.** 0066 §4 and 0096 are honoured. 0099 says host code is never published, but the SDK needs
  `Channels`, so `orrery-platform` is published as an SDK dependency, with an unchanged public SDK.
- **UX.** Bare `orrery` opens on Unix. Otherwise nothing changes on Windows or Linux; macOS gains real
  memory figures. The dropdown is the only new thing drawn.
- **DX.** A stray `cfg` fails with the trait to use. Extension authors see no change.

## Risks

- **No Mac in the loop.** With Docker and GitHub parked, macOS code is only proved by hand, on your Mac.
- **Churn.** About 166 non-test `cfg` lines move, which can regress Windows. Each step changes no
  behaviour first, and runs only the specs it touches.
- **One more published crate,** with its own release order and first-publish rate limit.
- **Unknown until run.** Terminal.app, launchd and case rules are read from code, not observed. Ink, the
  chat clients, `orrery-relay` and `orrery-oauth` were only searched, so they may add items.
- **Unix limit from step 0.** Ending a terminal client does not end a process it started.

## Decided by the user, 2026-11-03

- The hang fix ships with the rest, not alone: no release until all Mac work is done.
- Apple silicon only (the user's machine is an M5). Unsigned for now, signed once the account is bought.
- `orrery-platform` is published, because published crates depend on it.
- The user proves macOS by hand on the deliverables. The ADE is built later, in its own session.

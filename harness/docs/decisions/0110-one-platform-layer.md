# 0110 · One trait per concern, one implementation per OS

**Status.** accepted (the user, 2026-11-03)
**Date.** 2026-11-03
**Amends.** [0099](0099-everything-that-runs-is-an-extension.md): one host crate is published, as an SDK dependency.

## Context

About 166 non-test `cfg` lines were spread over 41 files. Home lookup was written six times and the socket
recipe in six places. Where Windows and Linux had an answer, macOS fell through to a default no one chose, and
bare `orrery` hung on Linux and macOS because a containment rule made for extensions was applied to the client
holding the terminal, which had only been verified on Windows.

## Decision

1. **`orrery-platform` owns what differs per OS.** One trait per concern (`Target`, `Paths`, `Env`, `Shell`,
   `Processes`, `Files`, `Service`, `Desktop`, `Stats`, `Channels`, `Terminal`), one implementation per OS
   (`windows.rs`, `macos.rs`, `linux.rs`, with `unix.rs` for what the last two share). `Os` picks at compile time.
2. **Nothing else asks which OS it is on.** `cfg(windows|unix|target_os)`, `cfg!(...)` and `consts::OS` appear only
   in that crate and in tests. `cargo xtask platform-check` refuses any other. The exceptions are named in it.
3. **Text and logic compile on every OS.** The traits of logic are implemented for all three on any machine, so
   macOS rules are tested from Windows. Only the traits that call the system are built for one OS.
4. **A terminal client stays in the host's process group on Unix.** Only the foreground group may touch a
   terminal, and the kernel stops any other.
5. **Published only because it must be.** `orrery-ext-api`, `orrery-config` and `orrery-policy` are published and
   depend on it. It is not an API for extension authors.
6. **Not shared with the ADE,** which keeps its own layer.
7. **macOS means Apple silicon** (`aarch64-apple-darwin`, M1 to M5). No Intel build. The binaries are ad-hoc signed
   until the Apple Developer account exists.

## Consequences

- A missing macOS answer is a compile error, not a silent `None`.
- `orrery-platform` compile-checks for all three targets from any machine; a crate with C dependencies does not.
- One more crate to release, first in the publish order.
- Ending a terminal client on Unix reaches the client alone, not a process it started.
- Some logic now exists in the harness and in the ADE. A fix in one is not a fix in the other.

## Open questions

- Whether to share a library with the ADE once both layers have settled.
- Whether a case-sensitive macOS volume should change policy matching. Today it folds case on every macOS volume.

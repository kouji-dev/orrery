# 0071 · The TUI opens before extensions are up

**Status.** accepted · 2026-10-24 (the user, in session)
**Amends.** [decision 0066](0066-every-extension-is-a-process.md) §2 and §8 (how a load that missed
the offers cache starts); [decision 0002](0002-declarative-ui-tree.md) (a screen is declared
before the session exists)

## Context

Bare `orrery` built the whole session — every installed extension loaded — before it started its
client, so nothing was drawn until the last extension answered. With the offers cache warm
(decision 0066 §8) no process starts at load and that took 0.3 s. With it cold, each extension had
to start once to say what it offers, one after another.

Measured on 2026-10-23 (Windows 11, debug build, 17 extensions, fixture provider, ConPTY):

| What | First draw |
| --- | --- |
| Offers cached | 0.33 s |
| Not cached, executables already seen by the antivirus | ~1 s to load, one at a time |
| Not cached, executables freshly copied (every `dev-extensions --shipped`, every install) | 7.7–8.6 s |

The last row is Windows Defender scanning each new executable on its first start: with the
executables already scanned, the same capture took 0.4 s. Starting all 17 at once made it worse
(11–14 s), and some ran past their 10 s start timeout, because the scans queue behind each other.

## Decision

1. **The client opens first.** Bare `orrery` starts its client, declares the screen (the banner,
   as the built session will declare it) and only then builds the session, on a thread of its own.
   The client's process starts before the build, so an antivirus scans it first.
2. **While the session is built** the input takes text and its hint line says
   `starting extensions… · messages wait`. A message or command sent then waits and is sent, in
   order, the moment the session exists (`… · 1 waiting`); Esc takes back what waited; ^D quits at
   once. The built session's own declaration replaces the screen whole.
3. **A session that will not start** says so in the input (`orrery could not start · ctrl+d to
   quit`, the reason under it). After ^D the reason is printed again and the exit code is the same
   as before (6).
4. **Installed extensions start four at a time** (`STARTS_AT_ONCE`), and the table admits them in
   discovery order whichever answered first, so which one holds a singleton and the registry's order
   never depend on timing. Four captures a scanned set in 0.4 s where one at a time took 0.8–1.3 s;
   more gains nothing and, behind an antivirus, runs into the start timeout.
5. **Unchanged:** `orrery run -p`, `serve`, `attach` and a client linked into the binary still build
   the session before anything runs; they only gain the parallel start. A `--json` pipe gets no
   screen.

## Consequences

- A cold first start shows the screen in ~1.6 s (the client's own scan) instead of 8–12 s; a warm
  one in 0.1 s instead of 0.33 s. The extensions still take as long behind it: a message sent at
  once is answered once they are up.
- The client starts with no `ORRERY_SESSION`: the session id is not known until it is built.
  ratatui attaches without one; Ink falls back to `default`, which this host does not check.
- Not done: capturing offers when `dev-extensions --shipped` copies the extensions, which would
  move the antivirus's scan from the first start to the build.

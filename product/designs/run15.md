# Run 15: Extensions loaded while a session runs take part like the others

Item: `Fmy5k6hy09u` (alone).

## 1. Problem

- **Who:** someone who installs an extension that may refuse a call (a guard) and types `/extensions reload`, as `docs-site/extend/install.md` says.
- **Today:** the reload answers "Attached", and the guard is never asked for the rest of that session. A new session asks it.
- **Cause:** `build.rs` gives the kernel its stage of interceptors (`ExtStage`) once, at the start, and only when something is registered by then.
- **Limits:** a session with no interceptor makes no call and no round trip for them (vision: defaults cost nothing).
- **Done:** a call allowed before the reload is refused by the guard on the first turn after it, in the real program.

- **Second cause, found by the test in the real program:** a reload was handed only *where* extensions are. Their `[extensions.<id>]` tables, `granted` and
  `resident` stayed those of the session's start. An extension installed after the start was therefore "not declared" (it may register nothing: no guard, no
  state, no command of its own), had no settings, and, with no record of what was granted, was given **everything its manifest asks for**, also what the
  person had refused at install. Seen: a tool that needs `net` ran after `net` was taken out of `granted`.

## 2. Patterns found

- **Ours:** `ExtStage` reads the registry at every call, and the kernel asks `covers(point)` before it uses the stage. So a stage over an empty registry already
  answers "nothing here". Providers, tools and commands are also read again after a reload (decision 0108 §2, "everything an extension serves follows").
- No outside pattern or library is needed: the live lookup exists, one condition at the start defeats it.

## 3. Impact

- **Files:** `orrery-harness/src/build.rs`, `stage.rs` and `orrery-kernel/src/turn.rs` (in `harness/core/crates`). No data, no wire, no key, nothing drawn.
- **Found by the attack on this design:** `turn.rs` keeps the conversation between two passes, and sends it in parts, only when there is *no stage at all*. With
  the stage always there, every session would read and send its whole history at each pass.
- **Decisions:** 0081 (interceptors) and 0108 (reload) are kept; the code now does what both say. No invariant moves.
- **Users:** a guard, a rewrite, a redaction or a rule loaded by a reload works from the next call. Someone who had one attached and idle will see it act.
- **UX, DX:** no new screen, key or message. An author sees what the page promises.

## 4. Options

| | Solves | Fits | Speed | Security | Simple | Undo | Sum |
|---|---|---|---|---|---|---|---|
| A. Always set the stage | 5 | 5 | 4 | 5 | 5 | 5 | 29 |
| B. Set it in `reload_tools` when something is registered | 3 | 3 | 5 | 3 | 3 | 4 | 21 |

B misses an interceptor registered while running, without a reload, and is a second place to remember.

## 5. Decision

A. We give up one lookup under a read lock at each of the five points in a session without interceptors. It has to stay under 1 µs.

## 6. Design

- `build.rs`: `set_remote_stage` without the condition. `ExtStage::any` has only its test left and goes.
- `turn.rs`, `build_context`: at the start of a pass, ask once whether the stage covers `context.build` and `provider.before`. Only those two can change what
  is sent, so only they give up the kept conversation. What was asked for `provider.before` goes with the draft (`Built`) to the point itself: a guard
  attached in the middle of a pass takes part from the next one, and never meets a kept conversation or a draft without its ids.
- Each load, at a start or a reload, hands the extension the settings held beside its grants (`params`).
- A guard on tools alone now keeps the conversation too: faster than before for whoever has one.
- `build.rs`, `Installed`: where the extensions are, their settings, and `granted`/`resident`, read by the functions a start uses. `reload_tools` takes it in
  place of the list of sources. What starts in the reload starts on it; an extension that stays keeps the settings its process was handed.
- **Failure:** unchanged. A guard that does not answer in time refuses the call (0081 §5).
- **Trust:** what an extension must declare to register an interceptor is unchanged.

## 7. Shared patterns

The registry is read when it is used, never judged once at the start. Added to `product/patterns.md`.

## 8. Tasks

1. The test in the real program, seen failing. 2. The change. 3. Docs: the page's sentence names interceptors; CHANGELOG.

## 9. Targets

- **Test** (`orrery-cli/tests/node_extensions.rs`): a call runs, another process installs a guard, `/extensions reload`, the same call is refused with the guard's
  reason, which holds a setting written after the start; and a tool that needs a permission the person did not grant does not run.
- **Kept conversation** (`orrery-harness/tests/kept_clearing.rs`): with a stage that covers nothing, and with one on tools alone, every pass is still an
  append; with one on `provider.before` each is whole, as today, and is asked once a pass.
- **Speed:** `covers` with 20 extensions and no interceptor under 1 µs, optimised.
- **Security:** nothing that was refused before is allowed now.

## As built

- Tests seen failing first: the guard (before the change, and still with the stage alone), the refused permission (with `granted` left as at the start), and the
  kept conversation.
- `covers` with 20 extensions and no interceptor: 0.38 µs optimised.
- After the review: a node's new session, and an editor's new thread over ACP, had the same second cause (`refresh_in`). They take `Installed::of` too, with
  a test. An extension whose table was deleted starts without it. The page says which changes count in the next session.
- The commands that list models and providers load a provider's extension: they had the same second cause (`load_providers` in `cmd/mod.rs`), and take
  `Installed::of` too. No test of its own.
- Also changed: `orrery-ext-api/src/offer.rs` (`forget_config`), `orrery-node/src/cmd/node.rs`, `orrery-cli/tests/node_sessions.rs`.
- Files: `orrery-harness/src/{build,stage,lib}.rs`, `orrery-kernel/src/turn.rs`, `orrery-cli-core/src/{session,flows}.rs`; tests
  `orrery-cli/tests/node_extensions.rs`, `orrery-harness/tests/{kept_clearing,stage,ended}.rs`; `docs-site/extend/install.md`, `harness/CHANGELOG.md`,
  `product/patterns.md`.

## 10. Way back

Put the condition back in `build.rs`; the change in `turn.rs` can stay.

## Left out, filed

- Older security items the design and the review found are in the private list, not here.
- Context sections of an extension attached by a reload do not appear when none existed at the start (bug item).
- `context`, `router` and `driver` keep the old process after an update (bug item).

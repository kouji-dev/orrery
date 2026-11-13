# Product and positioning · audit 2026-11-12

Whether the code supports the pitch, and where Orrery can win. The comparison table is in
[competitors.md](competitors.md). Numbers: [baselines-and-method.md](baselines-and-method.md).

**Verdict.** Pre-launch: the repository is private, with 1 to 3 downloads per platform binary per release. The
pitch is "shape every level, down to the loop" inside a fixed boundary. The shaping is mostly real. The boundary,
by default, is not, and the site claims more than the binary does.

## The pitch, as the owner states it (2026-11-12)

- Against Pi: **extensions in any language**. Pi's are TypeScript modules that run inside Pi's process.
- **Down to the loop**, and it has to be true.
- Not the lead: grants, consent and the ledger. They are the boundary every harness keeps, not the headline.

## Where it can win, and where it cannot yet

| | Evidence |
|---|---|
| Can win: an extension is any program | M: each extension is its own process with declared grants. Pi: "An extension runs inside the Pi process with the same operating-system permissions" |
| Can win: one UI declared once, drawn by every client | Read: the catalog and the conformance fixtures. Not run in Ink or the chat |
| Can win: small and fast | M: start level with `git`; 6 KB first request |
| Cannot yet: "any language" as shipped | SDKs for Rust and TypeScript only; Wasm does not run |
| Cannot yet: the boundary | M: the default shell reaches the network and writes outside the workspace (item 69) |
| Cannot yet: the polished default | No caret, no web tool, no highlighting, no resume picker ([ui-ux.md](ui-ux.md)) |

## Items to work on

- [x] **69 · The default shell goes around the boundary** · P1 · plan 52 C2
  - Where: `harness/core/crates/orrery-config/src/merge.rs:202-204`
    (`allow = ["tool(*)", "read(./**)", "write(./**)", "spawn(*)"]`).
  - Proof (M): `orrery permissions explain 'net(https://example.com)'` answers Deny, and `builtin.bash` running
    `curl https://example.com` returns 200. `builtin.write` outside the workspace is denied, and `builtin.bash` with
    `echo x > <outside>` creates the file. No prompt in either case.
  - Read: no OS sandbox code outside the k8s runner. `docs-site/extend/overview.md:44` says a determined extension
    "can reach around"; `harness/docs/architecture.md:49` says "Core-enforced".
  - Fix: shell is `ask` at a terminal and denied under `run -p` unless a rule allows it. Say on the site what is
    not sandboxed. An OS sandbox is its own, larger, plan.
  - Check: both shell calls are asked at a terminal and denied under `run -p`.
  - Touches a recorded decision: see [decisions-to-revisit.md](decisions-to-revisit.md).

- [x] **70 · The landing page states things the product cannot do** · P1 · plan 52 B4
  - `landing/index.html:1375`, `:1468`: `orrery publish`. M: "unrecognized subcommand".
  - `:38`, `:1294`: "Rust, Go or any Wasm language". `docs-site/extend/overview.md:37`: "Not runnable yet";
    `harness/core/crates/orrery-harness/Cargo.toml:96-100` names the gap.
  - `:1292`: "One static binary per platform … nothing to keep in sync". M: the first run downloads three
    extensions; a run is four executables.
  - `:1284`: `[memory] = pgvector`, `[tools] = … + jira · linear`, `[harness] flow = your own flow`. M: none of the
    22 listed extensions; no `flow` key in `reference/config-keys.md`.
  - Fix: cut, or label "planned" and "example".
  - Check: every command and key on the page exists in `orrery --help` or the config reference.

- [x] **78 · "Down to the loop" is not yet true** · P1 · plan 52 D1
  - What exists: 13 points where an extension acts (`docs-site/extend/the-loop.md:36-52`), plus `driver`,
    `run.send`, timers and holds ([decision 0078](../../decisions/0078-extensions-drive-the-run.md)).
  - What is recorded: "Nothing returns 'continue'" (0078 §6, decision 0008); core keeps the pass
    (`the-loop.md:54`).
  - What is missing (M: grep): no example under `harness/extensions/examples/` uses a driver; the landing page shows
    a `flow` key that does not exist.
  - Compare: Pi's `turn_end` handler can return `continue: true` (Pi `docs/extensions.md`, read 2026-11-12).
  - Fix: decide what "the loop" covers; ship one example that replaces the flow (plan, act, verify) with a driver
    and interceptors, with its fixture and its clip; show that example's real keys on the site; add a pass-level
    seam only if the decision asks for one.

- [x] **86 · Lead with "extensions in any language", and back it** · P2 · plan 52 D2
  - Today: SDKs for Rust (`orrery-ext-sdk`) and TypeScript (`@getorrery/ext`). The `python` and `process` runtimes
    run (`docs-site/extend/overview.md:39-40`) with no SDK. Wasm does not run.
  - Fix: the headline says any language; a table of language, SDK and status on `extend/overview.md`; one worked
    extension with no SDK, speaking the protocol directly; a Python SDK when asked for.

## Noted, not scheduled

- **Cloud scope.** Cloud 45,376 lines, relay 7,603, runner 8,963, CLI cloud and node files 16,857, against a
  9,753-line kernel; 68 of 320 commits in 30 days touched them. On standby by the owner's note.
- **The Claude sign-in.** `harness/extensions/crates/orrery-ext-provider-anthropic/src/oauth.rs:20` uses
  `claude.ai/oauth/authorize`. Anthropic's Agent SDK page says: "Unless previously approved, Anthropic does not
  allow third party developers to offer claude.ai login or rate limits for their products". For testing only for
  now; settle it before it is offered to anyone.
- **The headline.** Pi's README: "Pi is a minimal, extensible agent harness that you can make your own." Orrery's
  title: "The agent harness you shape at every level". Item 86 is the answer.

## Not checked

- What real users do: there are none yet to ask.
- Pricing and Cloud positioning.

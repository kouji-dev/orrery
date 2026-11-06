# Plan 48 · The Claude Code route

**Status.** Built and tested without a real call, 2026-11-06. Uncommitted, not released. Steps 16 and 17 wait.
**Goal.** With Claude Code installed and logged in, `orrery install claude-code` and `/providers` run
Orrery's own agent on that login.
**Covers.** The harness, its clients and the site; one small change in the ADE.
**Rule.** [Decision 0114](../decisions/0114-claude-code-login-orrery-agent.md).
**Mockups.** `H2-Context-20-models`, `H2-Sessions-24-oauth`, `H2-Sessions-28-firstrun`.

## Steps

Harness agent, in `harness/extensions/crates/orrery-ext-provider-claude-code`:

- [x] 1. **Manifest and crate.** Id `claude-code`, title `Claude Code (experimental)`, description
  `Run Orrery's agent on your own Claude Code login; experimental, so it can break or change billing.`
  `[requires] spawn = ["claude"]`, no `creds`, no `net`. The status check uses the broker a process
  provider already gets (`orrery-ext-sdk/src/guest.rs`).
- [x] 2. **Find `claude`.** The `command` setting, else the search path. On Windows also run an npm
  `.cmd` shim through `ComSpec`, with arguments in private temp files and the empty arguments quoted.
- [x] 3. **Auth.** `ProviderAuth` over `claude auth status`: exit 0 and `loggedIn` is `Ready`, showing
  the auth method and never an email. Exit 1 is `NeedsLogin` with `claude auth login`. Not found says
  how to install. `login` shows the command and rechecks; `logout` says `claude auth logout`.
- [x] 4. **Models.** The `initialize` control request, no model call. Aliases as ids, display names as
  labels, a window sheet.
- [x] 5. **The process.** The flags and environment of decision 0114 §5, built from the guest
  environment; `CLAUDE_CODE_EXTRA_BODY` for output tokens, effort and thinking. Tool names mapped to
  the wire and back: dots, the 64-character limit, the `mcp__orrery__` prefix.
- [x] 6. **The stream.** `stream_event` to `ModelEvent`, ending at `message_stop`. `api_error_status`
  and `assistant.error` to `ProviderError`, no retries. A frame it cannot read fails, naming the
  version found.
- [x] 7. **Hold.** MCP over the control channel. Hold `tools/call` by `claudecode/toolUseId`; the next
  `stream` answers them in order. Pool keyed by model, prompt, tools and history hash; at most three,
  five idle minutes. Cancel kills the process.
- [x] 8. **Replay.** History to frames: `shouldQuery: false` with its zero-turn `result` acknowledged,
  thinking left out.
- [x] 9. **Guard.** Read `rate_limit_event` at `result` and before answering held tools;
  `allowUsageCredits` setting.
- [x] 10. **Tests**, written and compiled by the agent, run by the main agent, one runner at a time.
  A scripted fake `claude` through the `command` setting replays frames recorded in the spike: text,
  tool hold, two tools, replay, 429, 529, 401, overage, cancel, an unknown frame. Both modes of the real
  binary: `orrery run -p --json`, and bare `orrery` driven through ConPTY. An ignored test runs the
  real `claude` against the local mock.

Clients, harness agent, same change:

- [x] 11. **`command` on the `oauth` node:** ratatui and Ink together, snapshots and conformance
  goldens; `@getorrery/chat` for the sign-in state, its first-run note and the `experimental` label.
- [x] 12. **The first-run hint** in `firstrun` props, goldens and `chat.component.ts`.
- [x] 13. **Docs.** `docs-site/use/providers.md` with a Limits section, `reference/config-keys.md` for
  `command` and `allowUsageCredits`, the manifest example. Then `node scripts/site/build-docs.mjs`.
- [x] 14. **Boards** drop their "not built" labels. `vision.md` row marked accepted.

ADE agent, in `after_pivot`:

- [x] 15. `new-session-flow.ts` gets `sonnet` as this kind's model field placeholder, not a filled default, and the fixture backend the
  kind. No `pnpm install` before `@getorrery/ui` 0.3.3.

After, only if the user approves each:

- [ ] 16. One real call on the user's login: a tool loop, then a forced replay, then the overage field.
- [x] 17. The list entry in `extensions.json`, at a release: 0.3.4, ahead of step 16, by the user's call (decision 0121).

## Impact check

- **Levels and invariants.** None moved. Policy, consent and trust stay in the core; a provider is
  already an extension.
- **Decisions.** Honours 0003 point 7, 0066 §5, 0096, 0099 and 0101. A conflict found while building
  stops the work.
- **UX, first seen.** The picker group, then the sign-in screen with the command in its box.
- **UX, keys.** `enter` checks now or continues, `esc` cancels. There is no copy key: flows take no keys on an element.
- **UX, loading.** The existing spinner while it waits for the login; about 3 s before a fresh process
  answers, under the normal thinking state.
- **UX, failure.** Not installed, not logged in, usage credits, and an unreadable frame each say what to
  do.
- **UX, empty.** No group until the extension is installed.
- **UX, 80 and 40 columns.** Drawn on `H2-Sessions-24-oauth`. The picker rows follow its usual
  narrowing, which that board does not draw.
- **UX, no colour.** `▲`, `✕`, `✓` and the words carry the meaning.
- **UX, compared with the best CLIs.** Claude Code logs in itself. Orrery never does here, because the
  login must stay Claude Code's.
- **DX.** Config alone reproduces it: `[providers.claude-code]`. The obvious name; the `command` setting
  doubles as the seam for a fake in tests; a mistake fails with the fix.
- **ADE.** Its "Claude Code" terminal agent is a different thing and stays. Two things carry the name;
  the harness route always says `experimental`.

## Risks

Everything in decision 0114's Limits, plus:

- **Core did change** (the user approved it, 2026-11-06): `ProviderDef` and the wire carry an optional
  `login_command`, and `/providers` draws the sign-in from it.
- **No `c` or `r` key on the sign-in screen.** Flows take no keys on an element, so it is the element above a
  question: Enter checks, Esc stops, every 5 s it rechecks by itself.
- **Listed before the real call.** Since 0.3.4 `/extensions` offers it and `orrery install claude-code` works
  by name (decision 0121), while step 16 is still open.
- **A rule narrower than `spawn(*)`** sees the program's full path, not `claude`, so `spawn(claude *)` does not
  match. The floor allows it, and a denial says how.

- **Not verified on the real service.** Every spike result is against a mock: whether a real API takes
  replayed history, real overage signals, real caching, reminders that appear only on a real account.
- **Windows first.** The spike ran only on Windows, with `claude` 2.1.318. macOS and Linux, including
  keychain login under the guest environment and whether `claude` exits when the extension dies, are
  untested.
- **`initialize` model fields** beyond `value` were not read.
- **Images in tool results.** `claude` inspects them itself: an error result lost its image, and my
  truncated test PNG became a text note. A valid image was not tried, so step 10 needs one.
- **Holds past six minutes.** A six-minute hold passed on default timeouts; longer is unmeasured,
  though the 10-minute park ends the process first.

## Notes

**Spike.** Throwaway, outside the repo: a local mock of the Messages API, driven through the real binary
with a dummy key. Results are in decision 0114.

**Why not Pi's cut.** It works, but without a relay each tool step pays with lost thinking and a moved
cache mark.

**Copilot CLI, parked by the user on 2026-11-05.** SDK commit `68b7db04`, read and not run.
- Tools, approvals, the system prompt and the prompt text can all be Orrery's. Its loop can be held the
  same way.
- There is no way to hand it structured history, only one text message.
- To resolve on return: whether a held call times out, and whether `mode: "empty"` hides the login.

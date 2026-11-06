# 0114 · Your Claude Code login, Orrery's agent

**Status.** accepted
**Date.** 2026-11-05
**Amends.** nothing. Honours decisions 0003 point 7, 0066 §5 and 0099.

## Context

People want to run Orrery on the Claude subscription they already have. Orrery will not offer
Claude.ai sign-in or hold those credentials: Anthropic's legal page bars third parties from both, and
decision 0003 point 7 bars borrowed identities. What is left is the real `claude` program, signed in
by its owner.

`earendil-works/pi-claude-code` does this with one run per model call, the whole history replayed each
time, and a loopback relay on `ANTHROPIC_BASE_URL` that repairs the request. Authorization headers
pass through that relay. The user ruled out any relay handling credentials, so the question was
whether the design holds up without one.

A spike ran `claude` 2.1.318 against a local mock with a dummy key, and a dummy OAuth token, a dead
proxy guarding every other route. No real model was called. It found:

| Question | Result |
|---|---|
| Are built-in tools, `CLAUDE.md` and memory off? | Yes. The model sees only Orrery's tools. A control run proved the switches matter |
| Is identity honest? | Yes. `claude-cli/2.1.318 (external, orrery)` and `cc_entrypoint=orrery` |
| Does Pi's cut, one turn then replay, work with no relay? | Yes, but a fresh process **drops signed thinking** from replayed messages, and the conversation's cache marks move on every call |
| Does holding the tool call work? | Yes. Next request: real tool results, signed thinking kept, cache mark on the tail, one model call per step |
| Can the tools live on the control channel, with no helper process? | Yes. `type: "sdk"` in the MCP config. A six-minute hold passed on default timeouts |
| Does cancel stop the request? | Yes. Killing the process closed the upstream socket; it exited in 59 ms |
| Is the usage-credit signal there? | Yes. `rate_limit_event` with `isUsingOverage: true`, right after `message_stop` |

## Decision

1. **An opt-in extension, `claude-code`, labelled experimental.** Not core, not shipped by default,
   never offered as a default. A second route beside `anthropic`, which stays as it is.

2. **The login stays Claude Code's.** Orrery reads `claude auth status` and tells the person to run
   `claude auth login`. It never reads, stores, forwards or refreshes a credential, and it declares no
   `creds`.

3. **No relay.** Orrery sets no `ANTHROPIC_BASE_URL` and sees no request or header. If this design
   stops working and a relay looks necessary, that comes back to the user.

4. **Honest identity.** `CLAUDE_CODE_ENTRYPOINT=orrery`, never another client's name.

5. **Orrery runs the agent.** `claude` runs with no tools of its own, no settings sources, no
   `CLAUDE.md`, memory, compaction, retries or session file, and Orrery's system prompt. Orrery's
   tools are offered over the control channel. `claude` asks for a tool; Orrery's loop applies policy,
   asks the person and runs it.

6. **Hold, then replay only when forced.** This is where Orrery differs from Pi.
   - A tool call stays open while Orrery's loop works, and the real result answers it. The process
     stays alive, so thinking and the cache are `claude`'s own, intact. One `Provider::stream` is one
     model call, and the `Provider` trait does not change.
   - A live process continues only when the request is its exact next step: same model, system prompt
     and tools, and a history matching what it holds.
   - Otherwise a fresh process gets the history replayed from Orrery's session store, which stays the
     record. That covers a crash, a closed idle process, an edit, Orrery's compaction, and a change of
     model, prompt or tools. Replay costs the thinking of earlier messages and one uncached call.

7. **The usage-credit guard stays.** A response marked `isUsingOverage` fails the turn with the fix,
   before any further model call. `providers.claude-code.allowUsageCredits = true` allows it. Default
   off.

8. **Starting `claude`.** The manifest asks for `spawn = ["claude"]`, shown at install. The broker's
   spawn is one-shot, with no stdin and capped output, so it cannot carry a live conversation. The
   status check goes through the broker, so a denied grant stops the route. The live process is started
   by the extension itself.

9. **Parked, not rejected:** Copilot's CLI route. Findings are in plan 48's notes.

## Consequences

- A new extension crate, three boards, and text in ratatui, Ink and `@getorrery/chat`. The core gains
  three optional provider fields on the wire (`login_command`, `login_warning`, `login_foot`), a sign-in
  flow in `/providers`, and top-level boolean provider settings.
- Orrery's model calls run on the person's plan limits. Anthropic's support article says `claude -p`
  and third-party use draw on them, and that a move to separate credits was paused on 2026-06-15, not
  cancelled.

**Limits**

- **Not supported by Anthropic.** The legal page does not address wrapping `claude -p`. A `claude`
  update can break this, and Anthropic can change how this use is billed or whether it is allowed.
- **Private wire.** `stream-json` frames, `shouldQuery` and the `sdk` MCP channel are what Anthropic's
  own SDK speaks, not a documented contract for others. A change fails the turn with the version found;
  there is no fallback.
- **What Orrery cannot remove without a relay:** a one-line `claude` agent preface, the billing header
  line, and an environment note with the working directory, platform, OS version and date. A few
  hundred tokens on every call, on top of Orrery's prompt.
- **Replay loses thinking.** After a replay the model does not see its earlier signed thinking.
- **Memory.** About 210 MB for each live process, measured on Windows. Idle ones close after five
  minutes, and at most three stay open.
- **Startup.** About 3 s to the first request of a fresh process.
- **Sign-in keys.** Flows take no keys on an element, so enter checks now and there is no copy key.
- **Long waits.** The extension is parked after 10 idle minutes, which ends its processes, so a long
  approval or tool run costs a replay.
- **The guard is after the fact.** The signal comes with the response, so that one response is already
  charged.
- **Only the login comes across.** The person's Claude Code settings, hooks, MCP servers and skills do
  not apply. `CLAUDE_CONFIG_DIR`, proxy and custom-certificate variables do not reach the extension
  (decision 0066 §5), so those setups fail.
- **Not contained by the broker.** The live process is a child of the extension, outside per-call
  broker checks. The extension has no credentials, but `claude` itself has the network.
- **Narrow errors.** At 40 columns an error line is cut before its fix, as for every provider.
- **No price or exact window.** Spend shows as `sub`; the picker's windows come from a small sheet.

## Open questions

- Does the real API accept a replayed tool loop with no thinking blocks? The mock cannot say. Needs
  one real call, which the user must approve first.
- Whether the guard's signal arrives on a real subscription as it did with a dummy token.

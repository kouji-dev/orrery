# 37 · The consent flow, built

**Goal.** A rule in the `ask` list asks the person. The run waits on a
`consent.request` with a deadline; a client that draws the consent element
shows it with what is about to happen (the diff, the command); the person
answers allow once, allow always, deny or deny always; the answer, or the
deadline's fallback, settles the call and is audited. `--consent` and the
profile's `consent` do what they say. Headless runs still never hang. Decision
[0041](../decisions/0041-consent-as-built-and-who-answers.md).

**Covers.** `architecture.md` §4.8 (policy, consent), §5.2 (`consent.request`,
`consent.answer`), §5.4 (deadline, fallback, headless).

**Crates.** `orrery-policy` (mode from config), `orrery-harness` (drop the
hardcoded `ConsentMode::Never`; wait on the answer), `orrery-kernel` (a call
that waits on consent), `orrery-transport` (`ConsentLedger`, already built),
`orrery-cli` (`--consent`, the answer path), `orrery-cells` / `@getorrery/cells`
and ratatui / Ink (the Tier 1 `consent` element).

## Impact check

| | |
|---|---|
| Levels | Permissions, UI |
| Invariants | 1, 2 (every call checked, every decision audited), 6 (a waiting call is bounded by its deadline), 11 (denial is a value) — all kept |
| Decisions | Builds `architecture.md` as specified; 0020 §2 (a typed command is its own answer) unchanged |
| Breaks one? | No |

**UX check.**
- The prompt sits in the dock above the input (decision 0004): who asks,
  what, why, the rule, and the diff or command.
- Keys: `y` allow once, `a` allow always, `n` deny, `d` deny always, Esc =
  deny.
- A countdown shows while it waits; expiry says `denied — no answer in 60 s`.
- Several prompts queue in order, never stacked.
- At 40 columns the diff folds; in mono the choices are words.
- No flicker while the countdown ticks.
- Matches Claude Code's permission prompt; the difference is four answers
  instead of three.

**DX check.**
- A rule author writes `ask = ["write(./docs/**)"]` and sees it work.
- `orrery permissions explain <call>` says which rule asks.
- A missing fallback is a load error naming the rule.
- A fixture provider turn that triggers an ask is the test fixture.

**Both modes.**
- Interactive: ConPTY, ratatui and Ink — ask, each of the four answers,
  expiry, two queued.
- Non-interactive: `run -p` denies at once by default, and `--consent always`
  allows. `serve` + `attach`: the prompt reaches the attached client, and the
  answer comes back over the control wire.

## Tasks

Each begins with a failing test.

1. **Mode from config.** `--consent` and the profile's `consent` reach the
   engine, clamped by the managed layer; the hardcoded `ConsentMode::Never`
   goes. Default: `once` at a terminal, `never` under `run -p`.
2. **The ask waits.** A tool call with verdict `ask` emits `consent.request`
   (subject, capabilities, reason, rule, surface, deadline) and waits on the
   ledger; answer → `PolicyEngine::consent`; expiry → fallback; everything
   audited.
3. **Nobody to answer.** No attached client can answer → denied at once,
   naming why (0041 §3).
4. **Remembered answers.** `allow always` / `deny always` hold for the
   session; the config write is left to 0041's open question.
5. **The element.** Tier 1 `consent` in `orrery-cells` and `@getorrery/cells`,
   drawn by ratatui and Ink; conformance fixture `ui-consent.jsonl`.
6. **Sub-agents.** A child's ask reaches the person through the same prompt,
   labelled with the agent (`sub-1 wants to write …`); a child that cannot
   prompt still fails the call with a typed error (§4.8).
7. **Verify.** ConPTY both clients at 100 and 40 columns, mono; `run -p` and
   `serve` + `attach`; `manual-testing` checklist `permissions-trust.md`.

## Done when

- A workspace rule `ask = ["write(./docs/**)"]` stops a write into `docs/`
  until the person answers in ratatui or Ink.
- Each of the four answers does what it says.
- An unanswered prompt denies at its deadline.
- `run -p` denies at once by default, and `run -p --consent always` does not
  ask.

## State

Built 2026-09-30. Tasks 1-4, 6, 7 done; task 5 done except the shared
conformance fixture.

**Decisions taken on the open points (no decision file: none contradicts
0041; say so if one is wanted).**

- **Modes.** `--consent always` **allows** every ask without prompting (the
  plan's Done-when), `once` asks the person and remembers `allow always` /
  `deny always` per rule for the session, `never` denies. The old help text
  ("always: ask every time") is replaced. Default: `once` at a terminal and
  under `serve`, `never` under `run`.
- **Config.** `consent = "always|once|never"` at the top level or in
  `[profile.<name>]`; the flag beats the profile; a **managed** layer's value
  is a ceiling for both (`orrery_config::profile::clamp_consent`).
- **Where the wait lives.** `orrery-policy` stays pure for `check`;
  `PolicyEngine::check_settled` / `settle` await a `Prompter` (trait in the
  crate) with a 60 s deadline. `PolicyCheck::check_settled` (orrery-tools) is
  what dispatch calls, so a tool-level `ask` and a broker-level effect `ask`
  both wait.
- **Remembered answers** are keyed by rule id, not by call, and live in the
  engine for the session. The config write stays 0041's follow-up.
- **Nobody to answer.** `run` and an empty `serve` deny at once with
  `no attached client can answer consent (…)`. "Attached but without a
  consent screen" is told apart since plan 36 task 9: a client that does not
  draw `consent`, or does not hold the grant, is denied at once naming why
  (`client "x" has no consent screen`); a `serve` + `attach` (agui) client has
  no manifest and still counts as able.
- **Live settlement.** `Hub::consent_resolved` sends
  `orrery.consent.resolved` when the first answer or the deadline lands, so
  every client drops its bar; before, only a re-attach did.
- **Sub-agents.** A sub-agent's tool call is remembered by call id
  (`CallOrigins`); an ask its tool raises through the broker is put as
  `sub-1 wants — …` with `subject: agent:sub-1`, while the check itself still
  runs under the main agent's rules (no behaviour change to enforcement).
- **Queued prompts.** One agent's tool calls run in turn, so a single agent
  never has two asks open; `+N queued` shows with several agents asking at
  once (element and counter are built; no ConPTY scenario reaches it).

**Not done.**

- ~~`ui-consent.jsonl` conformance fixture~~ — added by plan 36 (`SCENARIO_COUNT`
  32 in `orrery-client` and `@getorrery/client`): two asks open at once, one
  answered `allow-always`, one denied by its fallback. The element itself also
  has parity tests (`cells/tests/consent.rs`, `cells-ts/test/consent.test.ts`).
- The `ask` prompt carries no diff or command surface: the reason names the
  rule and the resolved target only.
- ~~Ink under ConPTY after plan 36's host change~~ — fixed in plan 36: the
  packaged-client path subscribed to the hub *after* declaring the screen, so
  the screen went out to nobody. It now subscribes first, as the linked client
  does. `consent.py --ui ink` passes at 100 columns (incl. the 60 s expiry)
  and at 40 mono.
- `permissions explain` already says which rule asks; no `fallback` key
  exists, so there is no "missing fallback" load error to write.

**Tests.** `orrery-policy --test consent_flow` (7), `orrery-harness --test
consent` (8), `orrery-cli --test consent` (6) and `--test consent_serve` (3),
`orrery-cli` unit `session::` prompter tests (3), `orrery-transport --test
consent` (3), `orrery-config --test profile` (7), `orrery-client-ratatui
--test consent` (8), `orrery-cells --test consent` (4), Ink `design.test.tsx`
(54), cells-ts `consent.test.ts` (4). Interactive: `manual-testing/scripts/
consent.py` (ratatui 100 columns, and 40 columns mono, every scenario; the 60 s
expiry included at 100).

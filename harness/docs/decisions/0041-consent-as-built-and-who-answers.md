# 0041 · Consent as built, and which client answers

**Status.** accepted — settled with the user on 2026-09-30; §3 narrowed by [0042](0042-required-elements-no-fallback.md) (a client without consent is refused, so only headless has nobody to answer); §2 enforced on every control path by [0058](0058-requests-carry-who-sent-them.md); what "allow always" covers amended by [0198](0198-an-allowed-command-is-allowed-in-the-workspace.md)
**Date.** 2026-09-30
**Amends.** decision [0037](0037-a-client-is-an-extension.md) §5 and its open question (attach does not refuse); `architecture.md` §4.8, §5.2 (as built)

## Context

`architecture.md` specifies consent: a rule in the `ask` list gives verdict
`ask`, the kernel emits `consent.request` with a deadline, a client shows it,
the person answers (allow once · allow always · deny · deny always), and
expiry resolves to the fallback (normally deny). Checking the code for 0037
found it is not built:

- `orrery-harness/src/build.rs` builds every engine with
  `ConsentMode::Never`, so every `ask` folds to its fallback — a denial.
- Nothing emits `Event::ConsentRequest`; the type, the AG-UI encoding, the
  answer path (`Control::consent` → `Hub::answer`) and the deadline ledger
  (`ConsentLedger`) exist and are tested, unused.
- `--consent` is parsed and read by nothing.
- The one live exception: a command a person typed counts as their answer
  (decision 0020 §2, `orrery-broker/src/gate.rs`).

0037 had set a default that attach refuses a session in which no client can
answer. With a deadline and fallback on every prompt nothing can hang, so that
default was wrong.

## Decision

1. **The flow is built as specified.** An `ask` emits `consent.request` with a
   deadline; the run waits on it; the answer or the deadline's fallback
   settles it; the answer is audited. `--consent always|once|never` and the
   profile's `consent` set the mode, within the managed clamp.
2. **Who answers.** A client answers only if it draws the `consent` element
   (0040 §4) **and** holds the `consent` grant (0037 §5). The first valid
   answer wins; the others see the prompt resolved.
3. **Nobody able to answer is not an error at attach.** A client without
   consent attaches normally. A prompt nobody attached can answer is denied at
   once (not after the deadline), and the denial names why: `no attached client
   can answer consent (client "x" has no consent screen)`. The model gets the
   usual typed `denied`.
4. **Headless stays headless.** The kernel's json output (0040 §3) answers
   nothing; `run -p` and CI deny asks unless `--consent` or the profile says
   otherwise, as today.

## Consequences

- A plan builds the flow: [plan 37](../plans/37-consent-flow.md). Plan 36's
  consent task depends on it.
- The Tier 1 `consent` element is drawn by ratatui and Ink, checked in the
  running TUI.

## Open questions

- Whether "allow always" is remembered per session or written to config
  (decision 0003 says a flow saves config keys). Default: per session; the
  config write is a follow-up.

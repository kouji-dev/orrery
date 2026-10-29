# 0058 · Every request carries who sent it; a question is answered by its asker; consent by the grant

**Status.** accepted, from platform decision [0016](../../../docs/decisions/0016-the-requester-answers.md), 2026-10-17
**Date.** 2026-10-17
**Amends.** decision 0045 §5 (the relay changes the `Hello`'s token *and* stamps who sent it);
0046 §3 (the container bridge forwards the sender); 0041 §2 (now enforced on every control path);
0002 §1 is kept: there is still one UI document per session, and the asker is a prop on the surface.

## Context

As of 2026-10-17:

- `serve_channel` hands every request to `Control::control` with no client attached
  (`orrery-transport/src/listener/channel.rs`).
- `consent.answer` goes straight to `hub.answer` (`orrery-cli/src/control.rs`). The consent board is
  consulted only for whether *anyone* can answer.
- A flow's `intent` is taken from whoever sends it first (`orrery-cli/src/flows.rs`).

The rule in 0041 §2 is therefore written but not kept, and a picker opened on one screen can be
answered from another.

## Decision

1. **A sender on every request.** Each connection gets a `ConnId` at admission. `Control::control`
   receives `(ConnId, request)`, and the sender carries:
   - `client`: the name from `Hello`;
   - `draws`: the elements it draws;
   - `grants`: what it holds;
   - `user`: the account's user, when relayed.
2. **The relay stamps the user.** Alongside removing the token, it adds `user` and `account` to the
   `Hello` it forwards. The node trusts these on `Admission::Relayed`, as it already trusts the
   relay's admission.
3. **The bridge forwards the sender.** A container session's inner `serve` sees the node's
   connection. The node puts the outer sender on each request it bridges.
4. **Consent is checked where it is answered.** A `consent.answer` from a client that does not draw
   `consent` or lacks the `consent` grant is refused with `code: "consent_not_granted"`, naming both
   requirements. The prompt stays open for the others.
5. **A flow's question has a `requester`.** The `ConnId` that sent the `command` is set as a prop on
   the Question or Form surface. `Flows::intent` refuses an answer from another connection with
   `code: "not_requester"`. Clients draw a surface whose `requester` is not theirs read-only, with the
   line "\<client\> is choosing…". When the requester detaches, its open flow is cancelled.
6. **Unchanged:** prompts (`turn.submit`, `run.send`) from any admitted client; the stream broadcast
   to every client; `run -p` (one client, the kernel itself); a local pipe client, which is its own
   requester.

## Consequences

- `orrery-proto`: a `Sender` type. `orrery-transport`: `ConnId` and a detach hook.
  `orrery-cli/src/control.rs` and `flows.rs` check it.
- `@orrery/chat`, the ADE and the ratatui and Ink TUIs draw the read-only state. A conformance
  fixture for it is required (0042).
- Tests: two clients, one asks `/model`, the other's intent is refused; a client without the grant is
  refused on `consent.answer`. Both run in the TUI through ConPTY and through `serve` + `attach`.

## Open questions

- Team grants: who may answer consent on a shared machine (platform `vision.md` §6.5).

# 0073 · The context API lists every call between host and extension

**Status.** accepted · 2026-10-25 (the user, in session)
**Date.** 2026-10-25
**Amends.** [decision 0016](0016-one-context-api-every-runtime.md) §1 (the list holds every call,
the host's own included, not only the state and agent calls)

## Context

Decision 0016 made `harness/protocol/context-api.json` the list of calls every binding must have,
with a test that fails when a binding lacks one. It lists ten: `state.*`, `events.*`, and
`agents.children`, `inspect`, `message`, `stop`.

Everything else an extension asks for or answers is outside it: `agents.spawn` and `join`,
`person.ask`, `session.read`, `judge.complete`, `broker.*`, `tool.call`, and the hooks
`policy.check` and `router.route`. So the TypeScript SDK lacks `agents.spawn`, `agents.join` and
`person.ask` and no test noticed.

Decisions 0074–0084 add about twenty-five calls
([`research/extension-api-additions.md`](../research/extension-api-additions.md)). Without this
decision they would drift the same way.

## Decision

1. **The file lists every call between the host and an extension**, each marked with who makes
   it:
   - `extension: true` — an extension asks;
   - `client: true` — a client asks;
   - `host: true` — the host asks an extension to answer: a tool call, or a hook such as
     `policy.check`, `driver.afterTask` or `interceptor.run`.
2. **One name in every runtime.** A call is named `area.verb` in the file, and the wire method is
   `area/verb`, with camelCase compounds as in `broker/fetchStream`. The Rust SDK and `@orrery/ext`
   use the same words, each in its language's case (`ctx.config_get`, `ctx.config.get`).
3. **A call is added to the file first.** It then lands in the Rust SDK and `@orrery/ext` in the
   same change, with:
   - a binding test that fails when either SDK lacks it;
   - its `docs-site/extend` page;
   - a conformance fixture.
4. **The calls that exist today are added now**, so the tests show what each binding lacks:
   `agents.spawn`, `agents.join` and `person.ask` reach `@orrery/ext`.
5. **An older guest is never broken.** A host call an older guest does not answer gets the
   host's default, as an `ext/load` field an older guest ignores does today (invariant 10).

## Consequences

- `context-api.json` grows from ten calls to every call. A binding test in the Rust SDK and in
  `@orrery/ext` checks it.
- `@orrery/ext` gains `ctx.agents.spawn`, `ctx.agents.join` and `ctx.person.ask`.
- Every later decision in 0074–0084 names its calls in this file before any code.

## Open questions

- Whether the file is generated from `wire.rs` rather than written by hand. Written by hand
  until the two disagree once.

# 0002 · The control plane is the web app

**Status.** accepted, settled with the user on 2026-10-11
**Date.** 2026-10-11
**Amends.** the first platform sketch (2026-10-11), which drew the control plane and the web app as two boxes.

## Context

The first sketch drew a back-office control plane with a separate web client. Managing machines,
extensions and agents, and chatting with a session, are what the same person does in the same place.

## Decision

1. **Orrery Cloud is one product: the control plane and the web app are the same thing.** It is served
   by one binary, which also contains the relay when self-hosted.
2. Its jobs:
   - accounts and plans;
   - pairing machines and clients;
   - the machine list, with presence and sessions;
   - the provisioner;
   - extension and agent management per machine;
   - user-layer config sync;
   - push;
   - **the chat**, the same chat every other client has.
3. **What the web app sets is a config key.** Editing a machine's extensions, agents or providers
   writes that machine's `config.toml`, and doing it by hand does the same (harness decision 0003).
4. **The chat is a client like any other.** It draws through the TS SDK and passes the conformance
   fixtures. The ADE embeds the same chat component.

## Consequences

- `cloud/` holds the server and the Angular + kouji-ui app ([`plans/03`](../plans/03-cloud.md)).
- The phone is this web app installed as a PWA ([`plans/06`](../plans/06-phone.md)).
- Rules out: a separate admin console, and a chat with its own logic.

## Open questions

- How a team shares machines and extensions (the teams plan).

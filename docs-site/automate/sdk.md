---
title: The SDK
section: Automate
order: 4
---

# The SDK

> **Not published yet.** The TypeScript client SDK, `@orrery/client`, lives in the repository at [`harness/clients/sdk-ts`](https://github.com/kouji-dev/orrery/tree/main/harness/clients/sdk-ts) and is marked private. It is not on npm. Until it is, use it from a checkout, or speak the [wire protocol](wire.md) directly.

`@orrery/client` is the TypeScript half of the client SDK. It is pure data, with no drawing:

- **`AguiSession`**: decodes frames, tracks `seq`, re-attaches with `since`, and sends control requests (`session.attach`, `turn.cancel`, `intent`, `consent.answer`, `query`).
- **`SurfaceStore`**: holds the surfaces a session describes, for your UI to draw.
- **Transports:** `HttpSseTransport` for `orrery serve`, `WebSocketTransport` for a node's `/ws` and the relay.

`session.httpAgent()` hands you the stock `@ag-ui/client` `HttpAgent`, unmodified, pointed at `POST /run`. A test runs that agent against a real kernel on every build, which is how Orrery checks that existing AG-UI clients work as they are. `frameOf(raw)` reads a frame off the wire: it lifts `seq` and Orrery's other extras out of `metadata.orrery`.

The main entry imports nothing from `node:`, so a web page bundles it as is. The Node-only parts (the `orrery-client/1` channel over `ORRERY_ENDPOINT`, reading fixtures from disk) are in `@orrery/client/node`.

## Send files

```ts
session.submit(text, [filePart(name, type, base64)]);
```

Files travel as AG-UI content parts in `turn.submit`'s `input.parts`. The limits are the same as `run --attach`: 5 MB a file, 10 MB a message.

## A client never writes state

AG-UI's shared state is bidirectional; Orrery's is not. `StateSnapshot` and `StateDelta` flow out of the kernel only. An edit a person makes goes back as an `intent`, which the kernel validates.

## Rust

The Rust equivalent is the `orrery-client` crate in the same repository, tested against the same conformance fixtures (`harness/clients/conformance`). It is not on crates.io either.

## Extensions are a different SDK

To write an extension rather than a client, use `@orrery/ext` (Node), `orrery-guest` (Rust to WebAssembly) or `orrery-ext-api` (native Rust). See [Write your first extension](../extend/first-extension.md).

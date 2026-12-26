/**
 * `@getorrery/client` — an AG-UI session and a `SurfaceStore`. Pure data, no drawing.
 *
 * The same two types as `clients/sdk-rs`, against the same conformance fixtures.
 * The session half sits on stock `@ag-ui/client`, which is what makes "existing
 * AG-UI clients work unmodified" a thing this repo checks rather than claims.
 *
 * ## Browser-safe
 *
 * This entry imports nothing from `node:` (checked by `test/entry.test.ts`), so
 * a web page, the desktop app's webview and a phone bundle it as is. What needs Node —
 * the `orrery-client/1` channel over `ORRERY_ENDPOINT`, and reading the
 * conformance fixtures from disk — is `@getorrery/client/node`.
 *
 * ## Transports
 *
 * `AguiSession` runs over a [`Transport`]: HTTP + SSE (`orrery serve` today)
 * or WebSocket (the node's listener and the relay, one frame per message).
 *
 * ## A client never writes state
 *
 * AG-UI's shared state is bidirectional by design; ours is not. `StateSnapshot`
 * and `StateDelta` flow outward only, and an edit a person makes arrives back as
 * an `intent` the kernel validates. Anyone porting a component that expects to
 * write state directly needs to know that.
 *
 * Implementation plan: `harness/docs/plans/08-protocol-transport.md`
 */

export * from "./events.js";
export * from "./anim.js";
export * from "./store.js";
export * from "./transport.js";
export { HttpSseTransport, type HttpTransportOptions, sse } from "./transport-http.js";
export {
  WebSocketTransport,
  type WebSocketCtor,
  type WebSocketLike,
  type WebSocketTransportOptions,
} from "./transport-ws.js";
export * from "./session.js";
export * from "./workspace.js";
export * from "./kept.js";
export * from "./cloud-events.js";
export * as conformance from "./conformance.js";

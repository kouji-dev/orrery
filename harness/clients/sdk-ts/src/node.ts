/**
 * `@getorrery/client/node` — everything in `@getorrery/client`, plus what only runs
 * in Node:
 *
 * - [`connectClient`]: `orrery-client/1` over `ORRERY_ENDPOINT` (a local pipe
 *   or stdio, through `@getorrery/ext`), for a client the host spawned;
 * - `conformance.load` / `loadAll` / `fixturesDir`: the fixtures, from disk.
 */

export * from "./index.js";
export * from "./channel.js";
export * as conformance from "./conformance-node.js";

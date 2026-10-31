# 0066 · Every extension runs in its own process, reached only through a supervisor

**Status.** accepted, settled with the user on 2026-10-21 and 2026-10-22; §2 (Idle) amended by [0089](0089-extensions-that-show-ui-stay-resident.md) (`resident`)
**Date.** 2026-10-22
**Amends.** [plan 20](../plans/20-every-kind-on-the-wire.md) (its tasks move into
[plan 39](../plans/39-every-extension-a-process.md); its open questions 1, 3 and 4 are answered
or re-asked below); [decision 0037](0037-a-client-is-an-extension.md) §3 (ratatui ships as its
own process, not `native`); [plan 36](../plans/36-clients-are-extensions.md) (a `tty` client's
channel is a per-spawn pipe, not a loopback TCP port); [plan 06](../plans/06-extension-host.md)
(the process runtime's channel, environment and supervision); invariant 5 (once plan 39 is done,
the facade names no extension but the session store).

> **Amended by decisions [0074](0074-calls-say-where-they-run-and-the-bus-grows.md) (an extension that declares subscriptions starts with the session), [0079](0079-sessions-through-the-host.md) (sessions through a host API, §10), and [0075](0075-model-calls-go-through-the-host.md), [0078](0078-extensions-drive-the-run.md), [0080](0080-context-compaction-and-memory-defaults-and-overrides.md)–[0084](0084-mcp-a-replaceable-connector.md) (what crosses the wire).**

## Context

- 21 of the 22 first-party extensions are `runtime = "native"`: compiled into `orrery` behind
  `orrery-harness` cargo features and registered by `register_native`. Only Ink runs as its own
  process.
- The user's requirements:
  - no extension inside the binary; each runs as a process beside it;
  - extensions load and unload at runtime, which Orrery Cloud needs;
  - a client is an extension, so `orrery` can run headless;
  - ours work exactly like a user's, in any language.
- Rust can load a library at runtime only through a C interface, and cannot unload one soundly.
  A crash inside a loaded library still takes the host down. Separate processes are the only way
  to load, unload and contain an extension.
- **Measured** on 2026-10-21 (Windows 11, 20 cores, release build). The real `orrery-jsonrpc`
  peer and `orrery-host-rpc` guest were used, Job Object included.

  | What | Cost |
  | --- | --- |
  | A small call in process | 0.23 µs |
  | The same call to a process over stdio | 110 µs |
  | The same call over an overlapped named pipe | 44 µs |
  | A 1 MB result, per crossing | ~4.5 ms, bound by JSON at ~230 MB/s, not by the pipe |
  | 20 extensions started in parallel | 62 ms |
  | Idle private memory per process | Rust 1.4 MB · Python 7.4 MB · Go 11.9 MB · Node 15.5 MB |

  A model turn takes 1–30 s.
- **The code on 2026-10-22:**
  - Only tools, commands, state and agent personas cross the wire.
  - No supervisor: a crashed extension's tools stay offered.
  - An extension's process inherits the host's whole environment.
  - Process extensions never receive their configuration: `ext/load` is sent `{}`.
  - No Rust SDK exists for process extensions.
  - The broker installs no network transport.
  - Ink's channel is a loopback TCP port.

## Decision

1. **One process per extension, ours included.**
   - Once plan 39 is done, no extension is compiled into `orrery`, the session store excepted
     (§10).
   - `runtime = "native"` is retired. It is already refused for an extension found on disk, so no
     installed manifest stops being valid, and the API stays `orrery-ext/1` (invariant 10).
   - First-party Rust extensions are `runtime = "process"` executables.

2. **The supervisor is the only way to reach an extension.** It lives in core: one actor (a tokio
   task with a mailbox) per extension. Every call, notification and stream to an extension goes
   through it, and every request from the extension (broker, state, events) comes back through it.
   - **First use.** It starts the extension on its first use, with a timeout covering the process
     start and the handshake. A call that outlives the timeout fails as a value naming the
     extension.
   - **Idle.** It tracks activity in both directions. An extension with nothing in flight, no open
     stream, no subscription or watch, and quiet for the configured time is shut down and
     **parked**. The next call starts it again.
   - **Crash.**
     - The crash is logged: exit code, last stderr, an audit entry.
     - Calls in flight end as values (invariant 11).
     - The next call restarts the extension through the same path as a first use, with
       exponential backoff.
     - N crashes within a window mark it **broken**. Calls then fail at once, naming
       `orrery ext show <id>`, until the window passes or the extension is restarted.
   - **Hang.** A missed heartbeat counts as a hang: the extension is killed and handled as a crash.
   - **Retries.** Only calls the manifest marks as safe to repeat are retried. Writes never are.

3. **Process management and messaging are separate.**
   - A `Launcher` per runtime starts, contains and kills a process. Launchers are core: what starts
     extensions cannot itself be one.
   - A `Connection` trait carries requests, notifications, cancellation and streams.
   - JSON-RPC 2.0 over a pipe is the first `Connection`, and an in-memory one serves tests. Another
     encoding can be added later without touching the supervisor.

4. **The channel is a per-spawn pipe with a one-time token.**
   - It is a named pipe on Windows and a Unix socket elsewhere. The host checks the token and the
     connecting process.
   - The extension's stdout is its own, for logs. Its stderr is kept as a ring for diagnostics.
   - Our SDKs and every first-party manifest declare the pipe (`[process] channel = "pipe"`).
   - A manifest that names no channel keeps stdio as today, so no valid manifest changes meaning
     (invariant 10).
   - A `tty` client (Ink, ratatui) gets the terminal on its stdio and the same kind of channel
     beside it, with no loopback TCP port.

5. **Nothing is inherited from the host's environment.**
   - An extension's process starts with only:
     - what the OS needs to run it: path, system root, temp, home, locale;
     - its channel and token;
     - its manifest's `[process] env`.
   - Its configuration (`[extensions.<id>]`) and its data folder arrive at load over the protocol,
     with `config/changed` sent on a change.
   - A secret reaches it only through its SDK's context, under a grant. Providers are open
     question 1.

6. **Storage.**
   - Small runtime facts go in `ctx.state`. The host owns it and writes it into the session, so
     resume restores it ([decision 0010](0010-extensions-register-at-runtime.md) §3).
   - Anything bigger belongs to the extension. It lives in a data folder the host names at load,
     and Orrery does not restore it.
   - Later, for Cloud: storage paths declared in the manifest, snapshotted and restored by Orrery.

7. **Every runtime's SDK has the same shape.**
   - The Rust SDK is new: a one-line `main` that serves an extension's existing `orrery-ext-api`
     implementation.
   - The Node SDK is `@orrery/ext`.
   - Both expose the same context: configuration, state, credentials, files and events. Each method
     is a protocol call to the host.

8. **What an extension offers is known before it runs.**
   - `orrery install` runs a new or updated extension once and caches what it registers, keyed by
     the executable's hash.
   - A turn's tool list comes from that cache, so starting on first use costs the model nothing.
   - A stale hash triggers a new capture.

9. **The cost is visible.**
   - `orrery ext list` shows every installed and configured extension: runtime, state, PID,
     private memory, CPU, uptime and restarts.
   - `orrery ext ps` shows the processes, the kernel included.
   - `--watch` refreshes in place. `--json` is for scripts, one line per tick under `--watch`.
   - `/extensions` in the TUI shows the same table, live.
   - All of it comes from the supervisor through one kernel request, `extensions/status`.

10. **The session store stays as it is for now.**
    - `orrery-ext-session-sqlite` stays linked and opens before any extension host.
    - Other extensions do not modify sessions except through the host.
    - Moving it into core with a session API for extensions is plan 39's "Later" work.

11. **Unchanged.**
    - json stays the kernel's machine output, not an extension
      ([decision 0040](0040-choosing-a-client-and-what-it-must-draw.md) §3).
    - WASM is out of scope: `orrery-host-wasm` is left as it is.

## Consequences

- [Plan 39](../plans/39-every-extension-a-process.md) builds this. Plan 20's tasks move there.
- `register_native`, `NativeRegistry`, the facade's extension features and `DefaultPackage` shrink
  one extension at a time, then go.
- `cargo xtask deps-check` loses the facade exception at the end, the session store aside.
- Shipping changes for every target:
  - Release archives, install scripts, the ADE's installer, node images and the k8s init ship an
    `extensions/` folder of executables per target.
  - Containers get Linux builds.
- Tests that build extensions in process move to the in-memory `Connection`, or to an installed
  fixture.
- An extension that read a secret from its environment breaks, by design. It asks through its
  context instead.

## Open questions

1. **Providers and the network.** Invariant 2 says extensions never hold a socket or a secret.
   Today's built-in providers hold both. Out of process, there are two ways:
   - **(a)** The provider dials itself and reads its key under a grant shown at install. This
     amends invariant 2.
   - **(b)** The host makes the request and injects the key, through a streaming `broker/fetch`.

   Providers stay linked until this is answered.
2. **Where shipped extensions live.** Either a read-only folder beside `orrery` that installed
   extensions shadow (plan 20 T6), or copies written into `~/.orrery/extensions` on first run
   (plan 20 T5).
3. **Policy and router hooks.** They run synchronously on every tool call and every message. They
   could become data the host evaluates, or an asynchronous call.
4. **A memory ceiling per extension**, as a config key.
5. **Hardening.** A child runs briefly before it joins its Job Object. Spawning it suspended closes
   that gap.

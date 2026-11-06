# orrery-ext-provider-claude-code

Run Orrery's agent on your own Claude Code login. Opt-in and experimental:
[decision 0114](../../../docs/decisions/0114-claude-code-login-orrery-agent.md) holds the rules,
[plan 48](../../../docs/plans/48-claude-code-route.md) the steps. How to use it, and its limits, are on
the site: `docs-site/use/providers.md`.

| Capability | Why |
|---|---|
| `spawn = ["claude"]` | The status check. The live process is started by this extension, outside per-call broker checks. |
| *(no `net`, no `creds`)* | `claude` owns its login and its network. Orrery never sees either. |

- `src/auth.rs`: finding `claude`, `claude auth status`.
- `src/launch.rs`: flags, environment, the Windows `.cmd` shim.
- `src/history.rs`: tool names on the wire, history to frames, "is this the exact next step".
- `src/map.rs`: `stream_event` to `ModelEvent`, errors.
- `src/live.rs`: one process, its control channel, and the pool.

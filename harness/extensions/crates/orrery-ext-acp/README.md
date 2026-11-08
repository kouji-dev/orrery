# orrery-ext-acp

Agents that speak the Agent Client Protocol (Claude Agent, Codex, Gemini CLI, Pi…) as providers of kind
`agent`. [Decision 0126](../../../docs/decisions/0126-other-agents-through-acp.md) holds the rules,
[plan 51](../../../docs/plans/51-acp-in-and-out.md) part B the steps. How to use it, and its limits, are on the
site: `docs-site/use/other-agents.md`.

`orrery install acp` installs this program; `orrery install acp:<id>` writes a package per agent (a copy of
the program, `agent.json`, an `orrery.toml` providing `<id>`) and installs it.

| Capability (per agent package) | Why |
|---|---|
| `spawn = ["<launcher>"]` | `npx`, `pnpm`, `uvx` or the local command: the agent's process. |
| `read`, `write` = `$WORKSPACE/**` | The `fs/*` requests the agent hands to Orrery, through the broker. |

- `src/client.rs`: one agent process, its ACP session, one turn, the pool, and the agent's requests.
- `src/map.rs`: `session/update` to `ModelEvent`.
- `examples/fixture_agent.rs`: the scripted agent the tests start. No model, no network.

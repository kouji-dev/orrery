# Competitors · audit 2026-11-12

Feature by feature against what `harness-v0.4.0` does. Index: [README.md](README.md).

**How to read it.** Stars, licences and versions are from `gh api`, run 2026-11-12. Other cells are verbatim quotes
from each product's docs, fetched the same day. "n/f" = not found in the pages read, which is not "does not have".
"~" = from a summary of a long page, not a quote. Orrery's column is measured on the binary.

| | Orrery 0.4.0 | Pi 1.5.2 | opencode 1.19.5 | Claude Code 2.1.322 | Codex 0.167.2 | Gemini CLI 0.68.0 | Goose 1.59.0 | Crush 0.101.0 | Amp |
|---|---|---|---|---|---|---|---|---|---|
| Licence | private repo; crates MIT | MIT | MIT | none listed | Apache-2.0 | Apache-2.0 | Apache-2.0 | FSL-1.1-MIT | n/f |
| Stars | 0 | 121.7K | 226.4K | 155.4K | 135.0K | 108.8K | 56.5K | 29.1K | n/f |
| Extensions | SDKs: Rust, TypeScript; any process | TypeScript, in-process | `.ts` / `.js` plugins | skills, agents, hooks, MCP | skills, plugins, hooks, MCP | prompts, MCP, commands, hooks, skills | MCP | skills, MCP, hooks | JS/TS on Bun |
| Extension isolation | own process, declared grants | same OS permissions as Pi | n/f | n/f | n/f | n/f | n/f | n/f | n/f |
| Reload | `/extensions reload` | `/reload` | n/f | n/f | n/f | n/f | n/f | n/f | n/f |
| Permission rules | allow / ask / deny + ledger | none | allow / deny / ask; base allows all | deny / ask / allow | approvals | n/f | auto, smart-approve, approve, chat | asks; allow and deny lists; `--yolo` | plugin decides |
| Shell by default | runs unasked, reaches the network | no ask | host user's authority | asks | network off | n/f | by mode | asks | n/f |
| OS sandbox | none | none built in | n/f | macOS, Linux, WSL2; off by default; none on native Windows | Windows; ~macOS, ~Linux | opt-in | "sandbox mode" | n/f | cloud only |
| Sub-agents | extension, not a default | no | yes | yes | yes | yes | yes | n/f | via plugin |
| Headless | `run -p`, `--json` | `-p`, JSON, RPC, SDK | `run`, server, SDK | `-p`, json, stream-json, SDK | `exec`, ~app-server | json, JSONL | `goose run` | n/f | SDK, JSON |
| ACP | `orrery acp` | n/f | `opencode acp` | n/f | n/f | `--acp` | server and client | n/f | n/f |
| Web tools | no | n/f | webfetch, websearch | WebFetch, WebSearch | web search | web_fetch, google_web_search | n/f | n/f | web_search |
| Sessions | `--continue`, `--resume` | `/tree`, `/fork`, `/resume`, `/export` | fork, undo, revert | resume picker, fork | resume, ~fork | resume, rewind, checkpoints | n/f | session picker | continue thread |
| Subscription login | Claude, for testing only | `/login` subscription | ChatGPT, Copilot | own | ChatGPT | free tier moved to Antigravity CLI | Claude, ChatGPT, Gemini via ACP | n/f | ChatGPT |
| Local models | Ollama, vLLM, any OpenAI-compatible | 15+ providers | Ollama, LM Studio, vLLM | n/f | ~Ollama, LM Studio | n/f | Ollama | Ollama | n/f |
| Replace the system prompt | `--system-prompt` | yes | per agent | `--system-prompt` | n/f | n/f | sub-agents only | n/f | n/f |
| Replace compaction | `compactor = "<name>"` | yes | config | `PreCompact` hook | n/f | n/f | n/f | n/f | n/f |
| Change the loop | add input between turns; the pass is fixed | `turn_end` may continue | n/f | n/f | n/f | n/f | n/f | n/f | n/f |

## The quotes that matter most

- Pi, README: "Pi is a minimal, extensible agent harness that you can make your own." and "Pi does not include a
  built-in permission system for restricting filesystem, process, network, or credential access."
- Pi, `docs/extensions.md`: "An extension runs inside the Pi process with the same operating-system permissions."
- opencode, `/docs/permissions`: "`shell` runs with the host user's filesystem, process, and network authority."
- Claude Code, `/docs/en/sandboxing`: "The sandbox runs on macOS, Linux, and WSL2. On native Windows, Claude Code
  runs commands unsandboxed." and "The sandbox is off by default."
- Codex, `agent-approvals-security`: "By default, the agent runs with network access turned off."
- Gemini CLI, docs home: "Gemini CLI was replaced by Antigravity CLI on June 18th, 2026."
- Claude Agent SDK, overview: "Unless previously approved, Anthropic does not allow third party developers to
  offer claude.ai login or rate limits for their products, including agents built on the Claude Agent SDK."

## Sources

`raw.githubusercontent.com/earendil-works/pi` (README, `docs/extensions.md`, `usage.md`, `rpc.md`, `sdk.md`,
`containerization.md`) and `pi.dev`; `opencode.ai/docs/` (permissions, plugins, server, sdk, acp, agents, providers,
tools, config, keybinds, cli); `code.claude.com/docs/en/` (sandboxing, permissions, sub-agents, headless,
agent-sdk/overview, cli-reference, hooks, plugins, tools-reference); `learn.chatgpt.com/docs/` (codex/cli,
agent-approvals-security, non-interactive-mode, windows/windows-sandbox, developer-commands);
`geminicli.com/docs/`; `goose-docs.ai` and the Goose README; the Crush README and LICENSE through `gh api`;
`ampcode.com/manual`, `/manual/sdk`, `/manual/plugin-api`, `/security`.

## Limits

- Several long pages were truncated when fetched; an "n/f" there is provisional.
- No competitor publishes start time, memory or binary size. The only measured comparison is start time on this
  machine: Claude Code 2.1.322 at 96 ms and an old local Pi (0.85.1) at 473 ms, against Orrery's 77 to 90 ms.
- Not compared: task success, cost per task, model quality.

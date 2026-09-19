# Running Orrery from source

There is no release yet. This is how to build the `orrery` binary and drive it
yourself, starting from a checkout.

Everything here was driven against the real binary rather than written from the
code. Where something does **not** work yet, it says so.

---

## 0 · What you need

- **Rust** (stable). Nothing else is required for the default build.
- **Node** only if you want node extensions or the Ink client. Neither is needed
  for a first run.
- No API key, and no network, for §3.

## 1 · Build

Cargo runs from the **repo root**, which is a virtual workspace. Its
`default-members` is the **harness** — every crate under `core/crates`,
`extensions/crates`, and the ratatui/json/ported clients. The ADE is a workspace
member but **not** a default member, so:

```powershell
cargo build          # the whole harness. Not the ADE.
cargo build -p orrery-cli   # just the binary and what it needs
```

Either gives you a binary that can do everything except talk to a hosted model,
because the provider features are **off by default**: each links a TLS stack,
and the default build pulls none. To reach a real model:

```powershell
cargo build -p orrery-cli --features anthropic,openai-compat
```

The binary lands in the workspace's shared target directory, not under the
checkout:

```
<worktrees>/.cache/cargo/<repo-id>/target/debug/orrery.exe
```

`node ~/.claude/scripts/cargo-shared-target.mjs` prints the exact path. Put it
on `PATH`, or set a variable and use it directly:

```powershell
$orrery = "<that path>\orrery.exe"
& $orrery --help
```

> **Careful with `cargo test`.** Running `cargo test -p orrery-cli` rebuilds the
> binary **without** your `--features`, silently replacing it. If `auth` starts
> reporting "this build has no `gemini` provider", rebuild with the features.

## 1b · The parts cargo does not build

The repo holds **two products**, and `cargo` builds one of them.

| You want | Run |
|---|---|
| The `orrery` CLI and every crate it uses | `cargo build -p orrery-cli --features anthropic,openai-compat` |
| Every harness crate, as libraries | `cargo build` |
| The **Ink** client (`--ui ink`) | `pnpm install` then `pnpm -C harness/clients/ink build` |
| **Node** extensions and their SDK | `pnpm install` (covers `clients/sdk-ts`, `extensions/node/*`) |
| The **ADE** desktop app (`Orrery.exe`) | `pnpm install` then `pnpm build` / `pnpm tauri` — a separate product |
| Absolutely everything Rust, ADE included | `cargo build --workspace` |

Nothing in §3–§9 needs the JS side. The Ink client is optional — the default TUI
is linked into the binary — and it only becomes selectable once `dist/index.js`
exists, which is exactly what the shipped `[ui.ink]` table points at.

`cargo build --workspace` pulls in the Tauri app and its native dependencies; it
is the slowest thing here and you do not need it to run the harness.

## 2 · Trust the workspace

A workspace nobody has vouched for does not get to load its own configuration,
extensions or interceptors. Until you answer for it, every command narrates a
warning:

```powershell
& $orrery trust grant C:\path\to\your\project
```

`orrery trust list` shows what is stored; `orrery trust revoke` takes it back.

## 3 · A first turn, with no key and no network

The **fixture provider** replays a recorded model stream from a `.jsonl` file.
This is how the entire test suite runs, and it is the fastest way to see the
whole loop — kernel, tool registry, policy broker, session store — without
spending anything.

Create a workspace with a file to read and two model "passes":

```powershell
mkdir demo; cd demo
"the harness read this line from a real file" | Set-Content notes.txt
```

`one.jsonl` — the model asks for the `read` tool:

```json
{"t":"started","id":"m1"}
{"t":"tool-use-start","call":"0192f3a0-0000-7000-8000-00000000c001","name":"read"}
{"t":"tool-use-delta","call":"0192f3a0-0000-7000-8000-00000000c001","json_fragment":"{\"path\":\"notes.txt\"}"}
{"t":"tool-use-end","call":"0192f3a0-0000-7000-8000-00000000c001"}
{"t":"done","stop":"tool-use"}
```

`two.jsonl` — it answers and ends the turn:

```json
{"t":"started","id":"m2"}
{"t":"text-delta","text":"I read the file."}
{"t":"done","stop":"end-turn"}
```

Run it:

```powershell
& $orrery --workspace . --state-dir .\.orrery `
    --provider fixture:.\one.jsonl --provider fixture:.\two.jsonl `
    run -p "read notes.txt and tell me what it says"
```

Each `--provider fixture:` is **one pass** of the model, in order; the last one
repeats. Add `--json` to see the raw AG-UI event stream — that is where you can
watch `TOOL_CALL_RESULT` come back with the file's real contents, which is the
proof the tool actually ran rather than the fixture just talking.

## 4 · A real model

Two ways in. **The API key is the one that works today.**

```powershell
$env:ANTHROPIC_API_KEY = "sk-ant-..."     # or GEMINI_API_KEY
& $orrery auth status
```

Or store it in the credential grant instead of your shell:

```powershell
& $orrery auth login anthropic     # choose "Paste an API key"
& $orrery auth login gemini
```

`auth status` says where you stand; `auth logout <provider>` forgets it.

> **Known limitation.** `orrery auth login anthropic` also offers a device-code
> flow. It reaches `console.anthropic.com` and fails, because the `client_id` is
> a placeholder until Anthropic publishes one. Choose the API-key option. The
> failure is honest, not a bug in the flow — the flow itself is tested.

Then drop the `--provider` flags and name a model:

```powershell
& $orrery --provider anthropic:claude-sonnet-4-5 run -p "summarise README.md"
& $orrery --provider gemini:gemini-2.0-flash run -p "..."
& $orrery --provider ollama:llama3 run -p "..."        # local, no key
```

`ollama:` and `vllm:` default to `localhost:11434` / `localhost:8000`.

## 5 · Interactive

Bare `orrery` in a terminal gives you the TUI:

```powershell
& $orrery
```

The renderer is chosen by where output goes — a TUI on a tty, line-delimited
JSON on a pipe — so `orrery ... --json` is the scriptable form and needs no
flag-juggling. `--ui <id>` picks a specific client.

## 6 · Sessions

Every turn is stored. Nothing here needs a model.

```powershell
& $orrery session list                 # id, turns, workspace
& $orrery replay <session-id> --json   # re-emit it as AG-UI events
```

`replay` is how any renderer can draw any past session.

## 7 · Extensions

```powershell
& $orrery ext list                     # what this build has
& $orrery install ./my-extension --to user --yes
& $orrery ext test my-extension        # starts the guest and reports
& $orrery remove my-extension
```

`ext list` reads manifests and does **not** start guests, so it reports
`unchecked` for anything with a guest rather than claiming `ok`. `ext test` is
the command that actually boots one.

`orrery install <name>` with a bare name means the signed registry. A
`github:`, `crate:`, `npm:`, git URL or local path works too, and those are
recorded unpinned — the registry is how you *trust* an extension, the other
sources are how you *try* one.

## 8 · Configuration

```powershell
& $orrery init                # write a starter profile into the workspace
& $orrery config              # explain what is in force, and from which layer
```

`orrery config` is worth running early: it shows every layer and which one won.

## 9 · Everything else

```powershell
& $orrery --help
& $orrery permissions --help   # why a tool call was allowed or refused
& $orrery ledger --help        # what was asked, decided, and by which rule
& $orrery telemetry --help     # model requests and routing decisions
```

---

## If something goes wrong

| Symptom | Cause |
|---|---|
| `this build has no <x> provider` | Built without the feature, or a `cargo test` rebuilt over it. Rebuild with `--features anthropic,openai-compat`. |
| `is not trusted, so its own configuration is not in force` | `orrery trust grant <path>`. |
| `not signed in to <x>` | Set the variable it names, or `orrery auth login <x>`. |
| `unrecognized subcommand` | Stale binary — rebuild. |
| It hangs on a prompt | `--json` refuses to prompt on purpose; run without it to answer interactively. |

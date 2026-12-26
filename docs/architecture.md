# Orrery platform — target architecture

What talks to what, and over what. The parts and their state are in [`vision.md`](vision.md) §2.

## The picture

```mermaid
flowchart LR
  subgraph Machines["Machines (same orrery node)"]
    VPS["Cloud instance<br/>a VPS we provision, priced monthly"]
    PC["Your PC"]
    ANY["Any machine you connect"]
  end

  subgraph Cloud["Orrery Cloud (self-hosted or hosted)"]
    CP["Control plane = web app<br/>accounts · machines · provisioner<br/>extensions · agents · config sync · push · chat"]
    RELAY["Relay<br/>routes sessions, cannot read them"]
  end

  subgraph Clients["Clients (same SDK)"]
    TUI["TUI<br/>ratatui · the app"]
    ADE["ADE<br/>chat + terminals"]
    WEB["Web app"]
    PHONE["Phone<br/>web app as a PWA"]
  end

  VPS -- dials out --> RELAY
  PC -- dials out --> RELAY
  ANY -- dials out --> RELAY
  CP -- provisions · syncs config --> VPS
  CP <-- who is online --> RELAY
  RELAY <-- "AG-UI, one session, all clients" --> TUI
  RELAY <--> ADE
  RELAY <--> WEB
  RELAY <--> PHONE
  CP -. "push: session X needs you" .-> PHONE
```

The web app is served by the control plane. It is drawn twice above, as the control plane (managing
things) and as a client (chatting), because it is both.

## The layers

| Layer | Made of | Exists as |
|---|---|---|
| **Runtime** | The harness: kernel, extensions, providers, policy | `harness/core/crates/*` |
| **Wire** | Events + UI tree → AG-UI frames | `orrery-proto`, `orrery-agui`, `orrery-transport` (pipe, HTTP+SSE; WebSocket to add) |
| **SDK** | What a client links to draw the wire | Rust `orrery-client`, `orrery-cells`, `orrery-anim`; TS `@getorrery/client`, `@getorrery/cells`, `@getorrery/anim`, `@getorrery/protocol` |
| **Node** | The runtime as a daemon, many sessions, auth | `orrery serve` today ([`plans/01`](plans/01-node.md)) |
| **Relay** | WebSocket router between clients and nodes | new ([`plans/02`](plans/02-relay.md)) |
| **Control plane / web app** | Accounts, machines, provisioner, sync, push, web UI | new, under `cloud/` ([`plans/03`](plans/03-cloud.md)) |
| **Clients** | TUI, desktop app, web, phone | ratatui, the app, json today |

## The paths

**A machine joins.**
1. The user runs `orrery node join <relay>` on the machine.
2. The node shows a device code, and the user approves it in the web app. (A cloud instance joins with
   a one-time token instead: `orrery node join --env-file`.)
3. Whenever it runs, the node keeps one outbound WebSocket to the relay, proves its key by signing the
   relay's challenge, and multiplexes all its sessions over it.
4. It takes its configuration from the control plane (`/node/config`), merged into its user layer
   (decision 0007; harness decision 0045).

**A client attaches.**
1. The client is paired to the account once (`orrery login`, a device code), then asks the control
   plane which machines and sessions it may see.
2. It opens a WebSocket to the relay, naming a `(machine, session)` pair, with its client token.
3. The relay checks the token's account owns that machine, and joins it to the node's stream.
4. The frames are the harness's own: `Hello`/`HelloAck`, then AG-UI frames out and requests in, each
   request answered by a reply (harness decision 0045).
5. A client that joins late gets a snapshot, then the live stream (harness decision 0006).

**Consent.**
1. The node publishes the prompt to every attached client.
2. If nobody is watching, the control plane pushes "session X needs you" to the phone. The push
   carries no content.
3. The first valid answer wins, and every client sees the prompt settled.

**A cloud machine is created.**
1. The user picks a size and sees the monthly price; the provisioner creates the VPS (decision 0005).
2. The VPS installs `orrery` and joins with a one-time token.
3. Each session on it runs in a container from the universal image; the repo's environment is detected and cached (decision 0006).
4. From then on it is a machine like any other.

## Where things live

| Data | Lives on | Never on |
|---|---|---|
| Code, session history | The node | Relay, control plane |
| Provider keys set in the web app | Control plane (encrypted), delivered to the user's nodes (decision 0007) | Relay |
| Provider keys typed on a machine | That machine | Relay, control plane |
| Machine `config.toml` | The node; keys set in the web app are synced into it | — |
| User layer (skills, theme, agents) | Account, synced to every node | — |
| Accounts, machine list, presence, plans | Control plane | — |
| Frames in flight (the session's AG-UI stream, and nothing else) | Relay, over TLS (decision 0008) | Disk |

## Repo shape (target)

```
harness/   runtime, node daemon, relay, SDK, TUI clients
ade/       desktop app (chat panel on the SDK)
cloud/     control plane server + web app (Angular + kouji-ui)
docs/      these platform docs
design/    synced designs
landing/
```

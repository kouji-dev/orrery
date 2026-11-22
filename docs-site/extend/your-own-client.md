---
title: Build your own client
section: Extend
order: 19
---

# Build your own client

An extension never draws: it composes [catalog](catalog.md) components. When the catalog lacks something (a Gantt chart, a domain view), you build **your own client**: one of Orrery's terminal clients as a library, plus your components, built into one program. The library is the ratatui client, in Rust (`--from ratatui`). It is installed like any [client](clients.md) and draws everything the built-in TUI draws.

## Scaffold one

![Scaffold your own client](../media/client-new.mp4)

```bash
orrery client new --from ratatui acme-client
cd acme-client
cargo build --release
cp target/release/acme-client .      # acme-client.exe on Windows
orrery install .
orrery --ui acme-client
```

`orrery client new` writes four files into `./acme-client` and fails, naming another name to use, if the folder exists:

| File | What |
|---|---|
| `Cargo.toml` | A project on `orrery-client-ratatui`, at the version this `orrery` ships. |
| `src/main.rs` | `Client::builder()` with one example component, `acme-client.card`. |
| `orrery.toml` | `[[provides.clients]]`: the executable, and `draws` listing the library's elements plus your kind. |
| `README.md` | How to build, install and add a component. |

The Ink library (`--from ink`) is retired (decision 0154): `orrery client new --from ink` is refused. Build on ratatui, or draw your piece as a [view](views.md) in the ADE (`orrery --ade`), in JSX with no client of your own.

## Add a component

A component draws one element id from that element's props, as ratatui lines:

```rust
use orrery_client_ratatui::{Client, Component};
use ratatui::text::Line;
use serde_json::Value;

struct Gantt;

impl Component for Gantt {
    fn lines(&self, props: &Value, width: u16) -> Vec<Line<'static>> {
        // one line per task, at most `width` columns
        vec![Line::from(format!("{} tasks", props["tasks"].as_array().map_or(0, Vec::len)))]
    }
}

fn main() -> std::process::ExitCode {
    Client::builder().component("acme.gantt", Gantt).run()
}
```

A closure `|props: &Value, width: u16| -> Vec<Line<'static>>` works too. Add the id to `draws` in `orrery.toml`.

| Call | Does |
|---|---|
| `Client::builder()` | The whole client, with no components of yours: what `orrery-ratatui` is. |
| `.component(id, c)` | Draw `custom` nodes and surfaces of kind `id` with `c`. `id` is `<ext>.<name>`. |
| `.build()` | Register the components. Fails with the fix on an id that is not `<ext>.<name>` or one given twice. |
| `.run()` | Build, then run as the host's client process (and answer the install-time fixture probe). Exits 2 on a build error. |
| `components::draw(id, props, width)` | What your component draws, for a test. |

## Declare the element

The extension that **sends** the element declares it, so every other client still draws something:

```toml
[[provides.elements]]
id       = "acme.gantt"
props    = "gantt.schema.json"     # a JSON schema for its props
fallback = "table"                 # a catalog element every client draws
fixture  = "fixtures/acme.gantt.json"
```

It sends a `custom` node with the fallback beside the props:

```json
{ "type": "custom", "kind": "acme.gantt",
  "props": { "tasks": [{ "name": "build", "start": 2, "end": 9 }] },
  "fallback": { "type": "table", "columns": ["task", "days"], "rows": [["build", "2-9"]] } }
```

Your client draws the Gantt chart. Every other client draws the table; one without the catalog draws the props as text.

With `fixtures = "fixtures"` in your client's entry, `orrery install` hands it `fixtures/acme.gantt.json` in probe mode and your component answers it. A client missing a required element is refused, as any client is; the library draws all of them, so yours passes from the start.

The worked example is [`harness/extensions/examples/acme-client`](https://github.com/kouji-dev/orrery-releases/tree/main/examples/acme-client): a Gantt chart, its schema, its fallback and its fixture.

## Typing in a component

While a placed surface has the keys (`F6`) and is typing into a `TextField` or a free `question`: characters, `Backspace` and `Esc` are its own, `Enter` (the prompt's submit chord) leaves typing in a field and answers a question, and `Shift+Enter` or `Alt+Enter` is a newline. The first `Esc` leaves typing; the next one dismisses the surface.

## Limits

- **A rebuild per upgrade.** A client needs a Rust toolchain and a rebuild on each Orrery upgrade you take: the library is compiled in.
- **Your component draws only in your client.** A Gantt chart in ratatui does not draw in the ADE or Cloud web; they draw the fallback.
- **Composed when built, never loaded.** No component is loaded at runtime; adding one means rebuilding.
- **Full screen maps styles.** In the full screen a named colour is drawn as the theme's (red, green, yellow, blue, magenta, cyan, gray), an RGB colour as given, with bold, dim, italic and underline; mono drops the colours.
- **Nested width.** In the full screen a component inside a placed structure is drawn at its pane's width (or the thread's); inside a `box` or a `row` it is narrower than that, so its lines wrap. Draw it at the top of the structure, or keep lines short.
- **One set per process.** Components are registered once, for the client's life.
- **Library version.** `orrery-client-ratatui` follows semver from 0.1.0. `Client`, `Builder`, `Component` and `components::draw` are its stable API; the rest of the crate is public for `orrery` itself and may change.
- **Not on crates.io yet.** The scaffold takes the library from the Orrery repository by version; point it at a checkout with `path = ...` to build offline.
- **One id, one declaration.** Two installed packages cannot declare the same element id: the second is refused at install. A sender picks the client by the id it sends; every other client draws the fallback.

# orrery-client-ratatui

The default Orrery TUI: the terminal client that ships inside the `orrery`
binary. No Node at runtime, same language as the kernel.

Plan: [`harness/docs/plans/09b-client-ratatui.md`](../../docs/plans/09b-client-ratatui.md)

## A library for your own client

Decision 0093: this crate is also how a person builds their own client. The
`orrery-ratatui` executable is `Client::builder().run()`; yours adds components,
keyed by element id:

```rust
orrery_client_ratatui::Client::builder()
    .component("acme.gantt", Gantt) // impl Component: props + width -> ratatui lines
    .run()
```

A `custom` node or surface whose `kind` was registered draws with that
component; any other keeps the fallback order (the sender's fallback, then the
text form). `orrery client new --from ratatui <name>` scaffolds one;
`harness/extensions/examples/acme-client` is the worked example; the guide is
`docs-site/extend/your-own-client.md`.

**Semver from 0.1.0.** The stable API is `Client`, `client::Builder`,
`Component` and `components::draw`. Everything else here is public for the
`orrery` binary and its tests, and may change in any release.

In the full screen a component is drawn through the shared cell renderer's
hook (`orrery_cells::catalog::set_custom_draw`): at its own width inside a
`box` or a `row`, keeping its colours.

Limits: a span's RGB colour is kept but drops its bold, dim, italic or
underline; the named colours become the theme's red, green, yellow, accent and
dim; an indexed colour is drawn in the theme's ink; without colour every span
is plain. A row wider than the width is cut with `…`.

## The hybrid screen

```
┌─ native scrollback ────────────────────────────┐
│  turn 1  (printed once, never redrawn)         │   ← selection + scroll are the terminal's
│  turn 2  (printed once, never redrawn)         │
├─ live region (ratatui viewport) ───────────────┤
│  turn 3  streaming…                            │   ← redrawn at the frame budget
├─ consent bar (when there is one) ──────────────┤
├─ composer ─────────────────────────────────────┤
└─ footer ───────────────────────────────────────┘
```

A settled turn goes through `Terminal::insert_before` **once**, keyed by run id,
and is never touched again: selection, the scrollwheel and `grep` on the
terminal's own buffer all keep working. Only the live region costs anything per
frame.

Two consequences worth knowing before changing anything here:

- **No alternate screen.** That second buffer has no scrollback; entering it is
  how a full-screen TUI throws the transcript away on exit.
- **No mouse capture, ever.** Capturing the mouse takes click-and-drag away from
  the terminal, which is the selection the whole model exists to preserve. See
  `src/terminal.rs`.

## What this crate does and does not do

It **draws**. All decoding, `seq` tracking and store mutation live in
`orrery-client`; nothing here parses an AG-UI event. It attaches over the
in-process transport exactly the way an external client attaches over a pipe,
and it reads `SurfaceStore`, never kernel state.

## Layout

| Path | What |
|---|---|
| `src/app.rs` | the loop, the scrollback/live split, the key routing |
| `src/live.rs` | the turn in flight |
| `src/scrollback.rs` | the `Scrollback` trait and its recording test double |
| `src/terminal.rs` | raw mode, bracketed paste, the real `insert_before` |
| `src/composer.rs` | input, history, `^C`/`^D`/`^L` |
| `src/footer.rs` | one line of cost and keys |
| `src/theme.rs` | its palette, built by `build.rs` from `ui/styles/tokens.json` |
| `src/widgets/` | one widget per `SurfaceKind`, each a pure function |

## Degradation, as asserted

| Surface | Constrained terminal |
|---|---|
| `diff` | markers always drawn; colour is the second signal, never the only one |
| `form` | over four fields ⇒ sequential prompts, one at a time |
| `table` | narrower than content ⇒ elide middle columns, never wrap a cell |
| `custom` | ⇒ the component registered for its kind, else the fallback, named |
| `markdown` | `complete: false` ⇒ plain text |
| `progress` | no `total` ⇒ no bar, because a bar that does not move is a lie |

Every one has a snapshot at 24 columns without colour in `tests/snapshots/`.

## Tests

```bash
cargo test -p orrery-client-ratatui
cargo test -p orrery-client-ratatui --test smoke -- --ignored   # the loop end to end
INSTA_UPDATE=always cargo test -p orrery-client-ratatui          # re-take snapshots
```

`tests/conformance.rs` runs all 16 shared fixtures and holds the check that
fails when `SurfaceKind` grows a variant with no widget.

## Not yet wired

`orrery-cli` still exits 2 for the bare `orrery`, so this client is not reachable
from the binary yet. That link belongs to plan 17.

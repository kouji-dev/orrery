# 0091 · UI ground rules: where every UI change starts

**Status.** accepted · 2026-10-31 (the user, in session); its open question on Ink is settled by [0096](0096-ink-moves-with-ratatui.md); rule 4 amendment proposed by [0124](0124-mods-a-surface-is-one-json-file.md) (a declared surface is one JSON file)
**Date.** 2026-10-31
**Amends.** nothing. It gathers the rules decisions [0002](0002-declarative-ui-tree.md),
[0037](0037-a-client-is-an-extension.md)–[0042](0042-required-elements-no-fallback.md)
and [0085](0085-the-client-draws-extensions-place.md)–[0090](0090-chart-raster-and-image.md)
already set, adds the ones the open UI discussion settled, and makes them the starting point of
every UI change.

## Context

- Plan 41 opened the UI: placements, the fallback order, chart, raster and image. Discussing what
  comes next (components extensions can define, a person's own client, the ADE becoming
  extensions), the same questions kept coming back: which client comes first, who draws, what an
  extension may ship, what happens on a client that lacks something.
- The user asked for one fixed list of restrictions that every UI discussion and plan starts
  from.

## Decision

**Priorities**

1. **The TUI comes first.** Every UI feature is designed, built and proven in the ratatui client
   first: at 80 and 40 columns, without colour, through ConPTY. The other clients follow in the
   same plan; the mockups still cover every client before it is built.
2. **One renderer per screen.** A person looks at one client per screen: one TUI (ratatui or Ink,
   never both), the ADE's agent view, Cloud web or the phone. Several clients may attach to one
   session (`orrery serve`); each draws the same document on its own, and nothing is shared
   between renderers. The ADE may show the TUI in a terminal or draw its own agent view of the
   same session: switching between them is switching client.

**What an extension may do**

3. **Extensions compose; they never draw.** An extension, the agent or the person describes a
   structure made only of components from the Orrery catalog, and the data bound into it
   ([decision 0092](0092-components-are-structures-bound-to-data.md)). No extension ships drawing
   code ([decision 0085](0085-the-client-draws-extensions-place.md) §3 stands).
4. **Two ways to declare.** A TOML file with no process, or a real extension whose code fills
   the data. Both reach every client as the same thing.
5. **The catalog is where the work goes.** It is large, versioned and drawable in a terminal
   ([decision 0094](0094-the-catalog-orrery-1.md)). Every component is built in ratatui first,
   then in the other first-party clients, with conformance fixtures.

**Clients**

6. **The document is the only contract.** No drawing code crosses between clients or languages:
   ratatui (Rust), Ink (React), the web shell (Angular, for the ADE, Cloud web and the phone), a
   person's own client in any language. Each draws the catalog itself; re-implementing per client
   is the accepted cost.
7. **Core means every first-party client draws it.** The first-party clients are ratatui, Ink and
   the web shell. A component is core once all of them draw it, proven by fixtures. A third-party
   client draws what it chooses; it is never refused for it (invariant 10).
8. **One fallback order, everywhere:** the client's own drawing, then the sender's fallback (a
   structure of catalog components), then the text form, the same in every client
   ([decision 0086](0086-tier-2-fallback-then-text.md)). Headless output gets the text form.
   Nothing missing is an error, and a degraded item still shows its owner.

**New component types**

9. **Only in a person's own client.** The ratatui and Ink clients are libraries a person extends
   with their own components and builds as their own client
   ([decision 0093](0093-your-own-client-from-our-libraries.md)). What they add is drawn only by
   that client; everywhere else rule 8 applies.

**Boundaries that never move**

10. `input`, `consent` and `trust` are the host's alone (invariant 12). Every placed thing shows
    who placed it. A person's own client is trusted code, installed with consent like any client.
    Every UI change is proven in both modes (the TUI through ConPTY; `orrery run -p`, `--json` and
    `serve` + `attach`), and a part nobody uses costs nothing.

## Consequences

- `CLAUDE.md` points every UI change here. Plans that touch the UI list which rules they rely on
  in their impact check.
- Ruled out, with these rules:
  - sharing drawing code across languages: React inside Angular, ratatui inside the web shell;
  - identical looks across clients: the same content and behaviour, each client's own look;
  - any guarantee that a third-party client draws extension components natively;
  - running UI code from another language inside a client (WebAssembly views and the like),
    until a measured need appears.
- Drawbacks:
  - Every catalog component costs one implementation per first-party client (three today).
  - A component that needs a drawing the catalog lacks has to wait for the catalog to grow, or
    live in a person's own client.

## Open questions

- Whether Ink stays held to the full catalog (rule 7), or becomes a reference client that falls
  back. Kept first-party for now; plan 42 measures the cost.

# 0093 · Your own client, built from our ratatui and Ink libraries

**Status.** accepted · 2026-10-31 (the user, in session); §3 amendment proposed by [0123](0123-our-catalog-in-a2ui-format.md) (a component type of your own lives in a catalog of your own)
**Date.** 2026-10-31
**Amends.** nothing. It builds on decisions [0037](0037-a-client-is-an-extension.md) (a client
is an extension), [0039](0039-extensions-provide-elements.md) (extensions provide elements; a
client lists what it draws) and [0085](0085-the-client-draws-extensions-place.md) (an element an
extension provides is drawn natively only by a client that implements it).

## Context

- Extensions compose catalog components and never draw
  ([decision 0091](0091-ui-ground-rules.md), [0092](0092-components-are-structures-bound-to-data.md)).
  Some people will still need a component the catalog lacks: a Gantt chart, a domain view.
- Loading foreign drawing code into a running client is unsafe in Rust: there is no stable ABI,
  ratatui's types do not cross a library boundary, and a panic in a plugin takes the terminal with
  it. Go has the same problem and answers it by compiling plugins in (OpenTelemetry's `ocb`, Caddy's
  `xcaddy`).
- A client is already something a person installs, with its own manifest and the list of elements
  it draws (`draws`). What is missing is an easy way to build one that keeps everything ours draws.

## Decision

1. **Our terminal clients are libraries.** `orrery-client-ratatui` (Rust) and the Ink client
   (`@orrery/client-ink`, TypeScript) each expose a builder. The library draws every Tier 1 element
   and the whole catalog; the person adds their own components, keyed by element id:

   ```rust
   orrery_client_ratatui::Client::builder()
       .component("acme.gantt", acme::Gantt) // a ratatui Widget drawn from the element's props
       .run()
   ```

   ```ts
   createClient({ components: { "acme.gantt": Gantt } }).run(); // an Ink component
   ```

2. **The result is the person's own client.** It is installed like any client (a package with
   `[[provides.clients]]`, its `draws` listing what it adds), with the same consent, the same
   required-element checks ([decision 0042](0042-required-elements-no-fallback.md)) and the same
   fixtures. It passes them from the start, because the library draws the required set.

3. **This is the only way to add a new component type.** The extension that sends one declares it
   with `[[provides.elements]]`: an id, a props schema, and a fallback made of catalog components
   ([decision 0039](0039-extensions-provide-elements.md)). A client that draws it uses its own
   drawing; every other client draws the fallback, then the text form
   ([decision 0086](0086-tier-2-fallback-then-text.md)).

4. **Composed when it is built, never loaded while it runs.** A Rust client compiles its
   components in. An Ink client bundles them in its package. Neither client loads drawing code
   at runtime, so the client is the one unit of trust.

5. **The libraries are versioned.** Each library follows semver. A client built against one
   version keeps working with every host that speaks its protocol version ([decision 0038](0038-the-client-role-on-the-wire.md)).

## Consequences

- `orrery-client-ratatui` splits into a library and a thin binary, with a registry of components
  by element id. The Ink client does the same.
- A scaffold: `orrery client new --from ratatui|ink <name>`. A docs page, "Build your own client".
  An example client with one custom component and its fallback, plus fixtures.
- Decision 0083's "no custom terminal components" still binds extensions. A person's own client
  is not an extension's drawing code; it is their client.
- Drawbacks:
  - A Rust client needs a Rust toolchain, and a rebuild on each Orrery upgrade the person takes.
  - Custom components are code the person maintains per client: a Gantt chart in ratatui does
    not draw in the web shell.
  - The library API becomes a public surface we keep stable.

## Open questions

- Whether the web shell (Angular) offers the same builder for the ADE and Cloud web, and how
  its components would be trusted there.

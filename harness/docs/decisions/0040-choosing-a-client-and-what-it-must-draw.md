# 0040 · Choosing a client, json in the kernel, and what a client must draw

**Status.** accepted — settled with the user on 2026-09-30; §4–5 (capability tier, safe defaults) withdrawn by [0042](0042-required-elements-no-fallback.md)
**Date.** 2026-09-30
**Amends.** decision [0002](0002-declarative-ui-tree.md) §2 ("every renderer must draw both") and §5 ("Clients **must** implement every declared mode"); decision [0037](0037-a-client-is-an-extension.md) §3 (json is not a client) and its open question; decision [0039](0039-extensions-provide-elements.md) §5 (install refuses only a client missing what it needs to run); the project `CLAUDE.md` "The UI contract enforces the experience"

## Context

With clients as extensions (0037), three things were left open. Which client
runs when the person names none, and what happens when the one they name is
not there. Whether the json output, which `run -p`, CI and evals depend on,
can be uninstalled like a TUI. And what a client that draws only part of the
contract may do: 0002 said every renderer must draw every Tier 1 node and
every mode, so a partial client was not a client, while a person writing
their own client will forget things.

## Decision

1. **ratatui is the default client, installed as an extension.** It ships as
   its own package, installed by default, not linked into `orrery`.
   Onboarding may later skip it for another client.
2. **Which client runs, in order:**
   1. `--ui <id>` — it must be installed, or `orrery` quits with
      `client "<id>" is not installed — orrery install <source>`.
   2. `[ui] default = "<id>"` in config — same rule: named, so never guessed.
   3. Neither set: the **first installed client of the fitting role**, sorted
      by extension id (never directory order) — `human` at a terminal,
      `machine` down a pipe or under `run -p`. When more than one fits, one line
      names the pick and how to change it: `using ratatui (2 clients
      installed; set [ui] default to choose)`.
   4. Nothing fits at a terminal: `no client installed — orrery install
      ratatui, or set [ui] default`, and quit.
3. **json is the kernel's machine output, not a client.** It prints the
   AG-UI events as JSON lines — the protocol itself, with nothing to draw — so
   `--json`, `run -p` and evals work with nothing installed. Step 2.3 down a
   pipe falls back to it when no `machine` client extension is installed. A
   `machine` client extension (another format) replaces it when chosen by
   `--ui` or `[ui] default`. It answers no prompts.
4. **Mandatory elements come in two tiers.**
   - **Required to run** — `layout`, `thread`, `message`, `input`, `footer`,
     `status`, and the fullscreen mode. A client missing one is refused at
     install and at attach, naming it.
   - **Required for a capability** — each has a safe default when the client
     does not draw it:

     | Element | Not drawn → |
     | --- | --- |
     | `consent` | every ask is denied; the denial names it: `client "x" has no consent screen` (decision [0041](0041-consent-as-built-and-who-answers.md)) |
     | `trust` | the workspace stays untrusted |
     | `exit` | a plain exit; the resume line goes to stderr |
     | `toast` · `notify` · `retry` · `update` · `mode` | the host's text fallback in the thread |

   Every other element is Tier 2 and falls back as 0039 says.
5. **A client declares what it draws; the host checks it three times.** Its
   `clients` entry lists the element ids it implements; conformance fixtures
   prove each claim (a claim that fails its fixture counts as not drawn).
   - **Install:** a warning listing what is missing and what each gap means.
   - **Attach:** one line naming the missing capability elements.
   - **When it matters:** the safe default's message names the element.
6. **First-party clients draw everything.** ratatui and Ink pass the whole
   conformance suite, as today; the tiers exist for clients others write.

## Consequences

- `orrery-client-json` moves under the kernel's output (no manifest); 0037
  §3's "json moves into a package" does not happen.
- The project `CLAUDE.md` rule becomes: every client draws the required-to-run
  set; a capability element it lacks falls back to a safe default and is
  reported; first-party clients draw all of it.
- Plan [36](../plans/36-clients-are-extensions.md) carries the build.

## Open questions

- Whether a person can mark a capability element "required" in their config
  (refuse a client without `consent`, say). Default: no; the managed clamp can.

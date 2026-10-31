# 0042 · Every Tier 1 element is required; a client missing one is an error

**Status.** accepted — settled with the user on 2026-09-30; its open question settled by [0086](0086-tier-2-fallback-then-text.md)
**Date.** 2026-09-30
**Amends.** decision [0040](0040-choosing-a-client-and-what-it-must-draw.md) §4–5 (the capability tier and its safe defaults are withdrawn); decision [0039](0039-extensions-provide-elements.md) §2 and §5 for Tier 1 (no fallback, install refuses); decision [0041](0041-consent-as-built-and-who-answers.md) §3 (a client without consent cannot be installed or attached, so "nobody able to answer" is only a headless case)

## Context

0040 split the elements a client must draw into "required to run" (refused
if missing) and "required for a capability" (a safe default and a warning:
no consent screen → every ask denied). The user's rule is simpler: the
harness declares what a client must provide; a client that does not provide
it is not accepted, and its author is told what to implement. A fallback
hides the mistake. The one fallback kept is choosing a client when none is
named (0040 §2.3).

## Decision

1. **The required set is every Tier 1 node and element:** `layout`,
   `banner`, `thread`, `message`, `input`, `footer`, `status`, `overlay`,
   `dock`, `consent`, `trust`, `toast`, `retry`, `update`, `exit`, `notify`,
   `mode`. It starts here and changes only by decision.
2. **A client missing one is an error, never a fallback.** Checked from the
   `draws` its manifest declares (proved by its fixtures) at install and at
   registration, and from what it declares at attach (`client/attach`, and
   the control wire's attach for a `serve` client). The error names every
   missing element and says to implement it:
   `client "x" does not draw consent, trust — implement them (see extensions/README.md, "Writing a client")`.
   Install refuses; `--ui` / `[ui] default` naming it quits; attach is
   refused.
3. **No element fallbacks for Tier 1.** 0040 §4's safe-default table is
   withdrawn; the host never substitutes text for a required element.
4. **The only fallback is choosing a client** — with no `--ui` and no
   `[ui] default`, the first installed client of the fitting role, by id
   (0040 §2.3). Unchanged.
5. **Headless is not a client.** The kernel's json output (0040 §3) draws
   nothing and answers nothing; `run -p` and CI deny asks unless `--consent`
   or the profile says otherwise (0041 §4). Unchanged.

## Consequences

- ratatui and Ink draw the whole set (they already do; their manifests
  declare it).
- The project `CLAUDE.md` UX rule returns to "a client that cannot draw it
  is not a client", for the required set.
- Plan [36](../plans/36-clients-are-extensions.md) task 7 refuses instead of
  warning; the fallback-sending work is dropped.

## Open questions

- Tier 2 elements an extension provides (0039): does a client that does not
  draw one get the extension's declared fallback, or is the element not shown
  on it? Undecided; nothing sends a fallback today.

# 0061 · `[profiles] default` picks the profile a session runs without `--profile`

**Status.** accepted, 2026-10-18 (gap found building decision 0060)
**Date.** 2026-10-18
**Amends.** decision 0060 §3 and §4 (`/profile use` writes a key rather than only advising `--profile`).

## Context

`/profile use <name>` had no key to write. `[profile.<name>]` tables are keyed by profile name, so
`profile.default = "x"` would collide with the `[profile.default]` table that gives the default
profile its content. Two precedents exist: `--ui` → `[ui] default` (decision 0040), and
`providers.default`.

## Decision

1. **`[profiles] default = "<name>"`** names the profile a session runs when no `--profile` is given.
   When the key is unset, the session runs `default`, the empty profile, or `[profile.default]`
   when that table is written.
2. **Order:** `--profile` → `[profiles] default` → `default`. A name that doesn't exist fails with
   the existing `NoSuchProfile` advice.
3. **`/profile use <name>` writes `profiles.default`** in the user layer (decision 0003). A hand edit
   does the same. `orrery profile list` marks the profile in use.
4. **A node session that names a profile** (`sessions.new { agent }`, Cloud web's picker, a handoff)
   wins over `[profiles] default`, as `--profile` would.
5. **It syncs** with the `profile` section (platform 0017).

## Consequences

- `profile::select` reads `profiles.default` when no name is given.
- `/profile use` writes the key.

## Open questions

None.

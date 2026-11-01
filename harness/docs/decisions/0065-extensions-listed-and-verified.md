# 0065 · Extensions are listed by keyword and verified through the signed index; `orrery publish`

**Status.** accepted, settled with the user on 2026-10-19 (the two tiers); the details below were
chosen while writing it. §1, §2, §3 and §5 superseded for the public index by
[0097](0097-the-index-lives-in-orrery-releases.md) (2026-11-01): one unsigned `extensions.json`
in `orrery-releases`, listed by pull request; §4 stands, amended by [0098](0098-install-by-runtime-and-managing-extensions.md) (a declared build step may run after consent)
**Date.** 2026-10-19
**Amends.** [plan 15](../plans/15-registry-supply-chain.md) (the registry gains a public index, a
remote fetch, and a publish path); platform decision
[0020](../../../docs/decisions/0020-two-products-two-sites.md) §1 (the gallery).

## Context

Plan 15 built a signed registry index: keys with validity windows, pins, grant diffs on install and
upgrade, and `unpinned = "refuse"`. It is "a pin list, not a package host". Three things are
missing:
- a public index;
- fetching an index over HTTPS (an install has no broker);
- any way for an author to get an extension listed.

pi.dev lists every npm package that carries a keyword, with no submission step, and asks users to
review code themselves. The owner wants both: open listing, and a verified tier.

## Decision

1. **Listed: open, no account, no review.**
   - An extension is listed when it is published to npm or crates.io with the keyword
     `orrery-extension` and an `orrery.toml` manifest at the package root.
   - A nightly job crawls both registries and checks each manifest against the schema. Packages
     whose manifest fails are skipped and the reason is logged.
   - It writes `extensions.json` for the site: name, version, kind, description, author, downloads,
     updated, the grants the manifest asks for, source, install spec, `verified`, report URL.
   - Listed extensions install by source: `orrery install npm:…` or `crate:…`. They stay unpinned
     (`pinned: false`, plan 15), and the gallery says so next to the grants they ask for.
2. **Verified: the signed index.**
   - `orrery publish` checks the manifest, runs `orrery ext test`, and reads the version already
     published to npm or crates.io. It computes the artifact's sha256 and opens a pull request to
     the public index repository `kouji-dev/orrery-registry` adding one entry: name, version,
     source, sha256, grants, author.
   - The repository's CI fetches the artifact again, re-checks the hash and the conformance run,
     and diffs the grants against the previous version.
   - A maintainer merges, and the index is re-signed with Orrery's key (plan 15's keyring, with
     overlapping windows).
   - It is published at `https://orrery.kouji.dev/registry/index.toml` with its signature.
3. **Bare names are verified names.**
   - `orrery install <name>[@version]` resolves only through the index; an unknown name is an error
     naming the index (plan 15).
   - A bare name belongs to whoever first verifies it. Its later versions must come from the same
     author.
   - Listed-only packages never take a bare name.
4. **The install fetches the index itself.** Installing is the person's own act at their terminal,
   not a session's tool call, so it doesn't go through the broker (the same reasoning as decision
   0051).
   - The fetch is HTTPS to the configured index: `[registry] index`, default the public URL.
   - The signature is checked before anything is read.
   - The fetch is recorded in the ledger and the audit stream.
   - Managed config may point to another index, or forbid the public one.
5. **Report and revoke.**
   - Every gallery card links to an issue template in the index repository.
   - A revoked version is removed from the index and added to its `revoked` list.
   - On the next index fetch, clients refuse to load it and say why.

## Consequences

- `orrery-registry` gains the HTTPS fetch and the `revoked` list. `orrery-cli` gains
  `orrery publish`.
- The manifest gains an optional `[listing]` table (image, homepage) for the gallery.
- New: `kouji-dev/orrery-registry` (the index, its CI, the issue template) and the nightly crawl,
  which writes `landing/extensions/extensions.json`.
- Docs: "Publish an extension" under Extend, and the threat model under Work safely, which says
  that a verified pin does not cover an extension's transitive dependencies (plan 15, open
  question 4).

## Open questions

- Revocation inside a key's validity window (plan 15, open question 1).
- Reviewing a WASM extension and a native one differently: the sandbox covers WASM, not native.

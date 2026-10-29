# 0028 · gopls installs with the project's own Go; only grammars are built by us

**Status.** accepted, settled with the user on 2026-10-29
**Date.** 2026-10-29
**Amends.** [0027](0027-repositories-and-builds.md) §5 (gopls was to be built and hosted by us).

## Context

Decision 0027 §5 moves the ADE's language-server and runtime packs to their upstream downloads. It
still had us build gopls, because upstream publishes no gopls binary. The owner then asked that the
ADE use the existing upstream artifacts instead of building each pack.

gopls can't work without the Go toolchain: it runs `go list` and `go env`. So anyone who gets value
from gopls already has `go`.

## Decision

1. **gopls installs with the user's Go.** The ADE runs
   `go install golang.org/x/tools/gopls@<pinned version>` into the pack's folder.
   - Without `go` on the PATH, the install fails and says so: Go 1.23+ is needed, from
     https://go.dev/dl.
2. **Grammars are the only packs we build.**
   - Upstream tree-sitter repositories publish C sources and WebAssembly builds, not the native
     libraries the ADE loads.
   - Grammars are kilobytes and build in a minute on one runner.

## Consequences

- The extensions workflow builds grammars only.
- `orrery-releases` stops receiving runtime and server packs. Existing `ext-*` releases stay for
  installs that still read an older index.

## Open questions

- Loading WebAssembly grammars would remove the last thing we build, at the cost of a wasm runtime in
  the ADE.

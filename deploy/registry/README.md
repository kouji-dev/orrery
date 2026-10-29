# orrery-registry

Orrery's public extension index: the **verified** tier of
[harness decision 0065](https://github.com/kouji-dev/orrery/blob/main/harness/docs/decisions/0065-extensions-listed-and-verified.md).
`orrery install <name>` resolves bare names here, and only here.

The index is a pin list, not a package host. Packages live on npm and crates.io;
this repository holds, for each verified version: its source, the sha256 of its
unpacked tree, the capabilities it asks for, and its author. The whole document
is signed with Orrery's key and served at
`https://orrery.kouji.dev/registry/index.toml` (+ `index.toml.sig`).

Listing without verification needs nothing from here: publish to npm or
crates.io with the keyword `orrery-extension` and an `orrery.toml` at the
package root, and the nightly gallery crawl picks it up as **unpinned**
(`orrery install npm:…` / `crate:…`).

## Layout

| Path | What |
|---|---|
| `entries/<id>/<version>.toml` | One `[[extension]]` per file, as `orrery publish` writes it. The source of truth. |
| `revoked.toml` | `[[revoked]]` — id, version, reason. Clients refuse these. |
| `index.toml`, `index.toml.sig` | Generated and signed on merge. Never edit by hand. |
| `scripts/` | What CI runs (Python standard library only). |

## Publish

1. Publish the version to npm (`npm publish`) or crates.io (`cargo publish`),
   with `orrery.toml` at the package root and the same version in both.
2. From the extension's directory:

   ```sh
   orrery publish --dry-run          # check it, print the entry, send nothing
   orrery publish                    # open the pull request (needs `gh auth login`)
   ```

   `orrery publish` checks the manifest, runs `orrery ext test`, downloads the
   published version, hashes it, and opens a PR adding
   `entries/<id>/<version>.toml`. `--json` prints the result for a script.
3. CI (`check.yml`) downloads the artifact again, re-checks the sha256 and the
   conformance run, checks the author, and writes the grant diff against the
   previous version; `comment.yml` posts it on the PR. A **new** capability is
   called out. `check.yml` runs the package's code (`orrery ext test`), so it has
   a read-only token and no secrets; `comment.yml` runs no PR code.
4. A maintainer merges. `sign.yml` rebuilds `index.toml`, signs it, verifies it
   and commits it.

**A bare name belongs to whoever first verifies it.** Later versions must come
from the same GitHub account; CI refuses a PR whose author differs from the
`author` of the versions already listed.

## Verify

```sh
curl -sO https://orrery.kouji.dev/registry/index.toml
curl -sO https://orrery.kouji.dev/registry/index.toml.sig
orrery registry verify --index index.toml --key <public key hex>
```

`orrery install` does the same before it reads a byte of the index, then checks
each package's sha256 and that its manifest asks for no more than the index says.
A verified pin does not cover an extension's own dependencies (its lockfile);
only the `wasm` runtime closes that.

## Report

Every gallery card links to the **Report an extension** issue template
(`.github/ISSUE_TEMPLATE/report.yml`). Say which package and version, and what
it does. Security reports that should not be public: use GitHub's private
vulnerability reporting on this repository.

## Revoke (maintainers)

One PR that:

1. deletes `entries/<id>/<version>.toml`, and
2. adds to `revoked.toml`:

   ```toml
   [[revoked]]
   id = "buildgraph"
   version = "1.1.0"
   reason = "sends the workspace to a third party (#42)"
   ```

On merge the index is re-signed. On their next index fetch, clients refuse to
install that version, and refuse to load it if it is already installed, printing
the reason.

## Keys and secrets

The index is signed with plan 15's ed25519 keyring.

| Name | Kind | What |
|---|---|---|
| `ORRERY_INDEX_SIGNING_KEY` | secret | The whole key file `orrery registry init` writes (`id`, `seed`). |
| `ORRERY_INDEX_PUBLIC_KEY` | variable | Its public half (hex), for the verify step. |

Make the key once, offline:

```sh
orrery registry init --index index.toml --key signing-key.toml --key-id managed
# prints the public key hex
```

Both live in a GitHub environment named `signing` (protect it to `main`); only
`sign.yml` uses it. Put the file's content in the secret, the hex in the variable, and the hex in
`ORRERY_KEYS` in `harness/core/crates/orrery-registry/src/remote.rs` (with its
validity window) so the `orrery` binary trusts it. Delete the local file.
Rotation: add the new key to `ORRERY_KEYS` with an overlapping window, ship a
release, then switch the secret.

## Serving

`sign.yml` commits `index.toml` and `index.toml.sig` to `main`. The site build
copies them to `/registry/` on `orrery.kouji.dev` (from
`https://raw.githubusercontent.com/kouji-dev/orrery-registry/main/`).

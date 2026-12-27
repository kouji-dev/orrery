# Run 10: The packages in what we ship have no known security problem

One item: `Fmy5jf7sp1s`, approved by the user on 2026-12-27. GitHub's list on that day: 159 reports, 5 critical, 44 high, 85 medium, 25 low.

## 1. Problem

- **Who, what:** everybody who runs Orrery runs other people's packages in it, in versions with holes that are public.
- **Limits:** no feature may change. Orrery's extensions built today must still load. The lowest Rust version creators need stays as declared.
- **Done:** no report is left for a package that ships and has a fix; what is left is named here with its reason.

What ships, out of the 159:

| Package | Ours | Where | The worst of it | Fixed in |
|---|---|---|---|---|
| `wasmtime`, `wasmtime-wasi` | 43.0.2 | the sandbox of extensions and views | on ARM processors, a program made for it leaves the sandbox (critical) | 48.0.7 |
| `gix` | 0.87.1 | git in the harness, the node and the git extension | a repository's own settings switch off the protection of its `.git` (high) | 0.90.0 |
| `rustls` | 0.23.40 | every connection | four, medium and low | 0.23.46 |
| `rsa` | 0.10.0-rc.19 | inside the desktop app's JavaScript engine | a key can be guessed from timing (medium) | 0.10.0 |
| `@angular/router`, `parse5`, `zod`, `dompurify` | | Cloud web; `zod` also in the SDK | high | see the audit |

The file system reports of `wasmtime-wasi` do not touch us: no extension is given a folder that way (`store.rs`, tested in `sandbox.rs`).
All other npm reports, four of them critical (`vite`, `cross-spawn`, `proxy-addr`, `piscina`), are in tools that build and test.

## 2. Patterns found (2026-12-27)

| Candidate | Fits | Does not |
|---|---|---|
| Raise the version to the lowest supported line that has the fix, and stay on long-term lines: [Wasmtime's own policy](https://bytecodealliance.org/articles/wasmtime-lts), 48 gets fixes for 24 months, 43 none any more | Few changes, fixes keep coming | |
| Newest of everything | No second round soon | Wasmtime 52 needs Rust 1.98, we build with 1.97 |
| Force versions of packages of packages (`overrides` in pnpm) | The only way when a package pins an old one, as `monaco-editor` does with `dompurify` | Runs a pair its author did not test |
| A check that fails when a known hole is in the lock file ([cargo-audit, cargo-deny](https://safeguard.sh/resources/blog/cargo-audit-vs-cargo-deny-comparison), `pnpm audit`) | Tells us next time | A new report stops unrelated work |

## 3. Impact

`Cargo.toml`, `Cargo.lock`, the example client's own `Cargo.lock`; `orrery-host-wasm`, `clients/app/src/wasm_views.rs`, `orrery-runner`,
`orrery-ext-git` where their interfaces moved; `pnpm-lock.yaml`, maybe `pnpm-workspace.yaml`. The minimum Rust version to build the app is
1.97 already (`nsh-js`). Nothing a person sees.

## 4. Options

| | Solves | Fits | Speed | Security | Simple | Undo | Total |
|---|---|---|---|---|---|---|---|
| A. Only what ships | 4 | 5 | 5 | 4 | 5 | 5 | 28 |
| B. What ships, then the tools as far as their own ranges and a few overrides allow | 5 | 5 | 5 | 5 | 4 | 5 | 29 |
| C. Newest of everything | 5 | 2 | 4 | 5 | 1 | 2 | 19 |

## 5. Decision

B, in groups, each tested before the next.

## 6. Design

1. **rustls** to 0.23.49 in the lock file alone.
2. **wasmtime, wasmtime-wasi** to 48 (48.0.12), the line with long support. Extensions are stored as wasm and compiled on load, so an
   installed one keeps working; a compiled cache, if there is one, must be keyed by the version.
3. **gix** to 0.90 or the newest that builds with our Rust.
4. **rsa** only if the JavaScript engine allows it; else recorded: it is used on the person's own machine, where the advisory calls it fine.
5. **The example client's lock file.**
6. **npm:** everything within its declared range first; then an override only for a package that is pinned and has a report, each with its
   reason in a comment. No new major version of a direct dependency.

What fails if a part is wrong: the build, or the suites of that group. No data changes shape.

## 7. Shared patterns

`patterns.md`: a package that guards a boundary (sandbox, TLS, git) stays on a line that still gets security fixes.

## 8. Tasks

Rust (1 to 5), then npm (6): they share no file, but both build, so one after the other.

## 9. Targets

- GitHub's list, compared with the new lock files: 0 critical and 0 high in what ships; every one left named here.
- The suites of `orrery-host-wasm`, `orrery-app`, `orrery-runner`, `orrery-ext-git`, transport and relay pass, with no new failure in the whole.
- A WASM extension built before the change loads. Its first load and call no more than 20% slower. The release binary no more than 5% larger.

## 10. Way back

Revert the commit.

## 11. After the attack on the design (this section wins)

- **`monaco-editor` goes to 0.58**, in place of an override for `dompurify`: Monaco imports a copy of its own (3.2.7 in 0.55.1, 3.4.17 in
  0.58), so an override would have turned the audit green and changed nothing. What stays in 3.4.17: two reports about
  `SAFE_FOR_TEMPLATES`, an option for template engines, checked not to be used by Monaco, and one with no fix. A test reads the version out of the
  built web bundle. The peer range of `@kouji-ui/core` (`^0.55.0`) does not name 0.58: allowed in the workspace file, noted for its next release.
- **`zod`:** the hole needs an array of any length from outside. `@ag-ui` 1.0.8 no longer brings `zod`; Angular's goes to 4.6.6 or newer.
  `@a2ui/web_core` still asks for zod 3, which gets no fix, in its newest version too: left, named, and in the bucket.
- **`rsa` 0.10.0** is inside the range the JavaScript engine asks for: tried with the lock file alone.
- **The Performance view** is built with a lock file git ignores, so nobody is told about its packages. Its lock file is tracked from now on.
- **No compiled extension is kept on disk** (`wasm_views.rs:715`, in memory by path, time and size), so no cache to key.
- **Tests added:** a repository whose own settings switch the protection off, opened as somebody else's; the version in the web bundle.
  Before the change, one tool and one view are built and kept, then loaded with the new sandbox by hand: a tracked binary would age.
- **Speed is measured in the host's own release test**, load and call; the size as the growth of that program against the size of the app.
- The Rust version the workspace declares (1.86) is that of the published crates; none of them uses these packages.
- **Tests, corrected:** our git code only reads repositories and writes none out, so the `gix` hole is hard to reach through us, and a test of it
  would test `gix`. The test of this run is every report of GitHub's list, by its range, against our lock files: 159 of 159 hold before.
- **Changed while building:** the Performance view's lock file stays untracked: a release resolves it fresh, which brings fixed versions, and a
  tracked one would change by itself at each version bump. `rsa` cannot move: `quickjs-jit-stdlib` asks for a feature 0.10.0 no longer has.
  Monaco uses neither option behind the two last `dompurify` reports. `@hono/node-server` 1 comes with the video recorder only, never shipped.
  One Monaco in the workspace needs an override, as `@kouji-ui/core` names 0.55; it goes with that library's next release.
- **Files changed:** `Cargo.toml`, the three lock files, `cloud/web` and `ui/angular` `package.json`, `sdk-ts/package.json` (`@ag-ui` 1.0.8 takes the
  `zod` it finds, so the client names 4.6.6 itself), `pnpm-workspace.yaml`; `ui/angular/src/lib/code/monaco.ts` and `cloud/web/src/monaco.worker.ts` (Monaco's new entry points; the
  hand-written `monaco-edcore.d.ts` is gone); `app/src/wasm_views.rs` (an argument that no longer exists).
- **Found on the way and fixed:** `orrery-host-wasm/src/engine.rs`: a call cancelled while its extension was starting settled as a start error,
  about one time in six. The test makes the call 100 times and failed each run before the fix.
- **`@getorrery/ui` now needs `monaco-editor` 0.58** (its peer range): 0.55 has neither the new paths nor the fixes. For the release notes.
- The version in the web bundle was read by hand (3.4.17); a lasting check of all packages is a bucket item.
- **Speed, measured:** old and new program in turns, 15 runs each: load 30.2 → 29.7 ms; a call 0.100 → 0.123 ms, 24% more, over the 20% set here.
  Accepted: 0.02 ms for each tool call, and staying on a line without fixes is the alternative. The program grew 0.8 MB, web app +4.8%.
- **Async components are off** in the engine (`concurrency_support(false)`): our interfaces have none, so it is only more for a guest to reach.
- **After the review:** a guest that traps or runs too long while it starts settles as it does later, in the host and in the desktop's views (which
  blamed the wrong crate); tests use a hand-written component that loops or traps at start. Nobody runs `wasm` tools yet
  (`docs-site/extend/overview.md`), so the host's part reached no one. The peer rule in `pnpm-workspace.yaml` was not needed.
- **`loadMonaco` lost three small parts** Monaco's new feature list leaves out: "paste as", "move selection left/right", semantic tokens. Our view
  is read-only and uses none; for the release notes, as the function is public.
- **Correction on `zod`:** `@ag-ui/client` 1.0.8 did not drop it, it asks the app for one (3.25.18 or 4) and uses it on server events. Without a
  version of ours, an app with an old 4 would keep the hole. `zod` 3 under `@a2ui/web_core` is installed with `@getorrery/ext` and never run by it.
- **The sandbox's ceilings, older than this change:** the 64 MiB counted for each memory, and a table had no size limit. Now one memory for a guest
  and 65,536 entries for a table. A component made of several modules with a memory each no longer loads; ours have one.
- **Language features 48 turned on and our guests never use** (GC, exceptions, typed function references) are off, as in 43.
- The Performance view's packages (item 5 of the security review) are part of the bucket's check of all lock files.
- **After the full test run:** `rustls` is 0.23.47, not 0.23.49. From 0.23.48 it marks the `ring` provider as outdated, and the lint check of
  the CI refuses that. Every report is fixed from 0.23.46 on. Moving to another provider is in the bucket.
- `e2e/extension.spec.ts:34` fails now and then: the page drops unsaved switches when the settings are read again. Code this run does not touch;
  in the bucket.
- The root lock also takes small patch versions that came with the updates (`anyhow`, `serde_json`, `libc`, `syn`).
- **Also changed:** `orrery-host-wasm` `src/limits.rs`, `tests/cancel.rs`, `tests/limits.rs`; `cloud/Dockerfile`, `cloud/web/e2e/instance-boot.ts` and
  `harness/docs/running-locally.md` (Rust 1.97), `cloud/web/e2e/session-changes.spec.ts`, `docs-site/extend/views.md`,
  `harness/docs/plans/00-overview.md`. Decisions 0197, 0198 and 0199 are marked accepted, 0041, 0132 and 0153 point to them, and `harness/docs/vision.md`
  has their rows.

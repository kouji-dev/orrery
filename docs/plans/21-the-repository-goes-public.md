# 21 · The repository goes public: clean, built only by GitHub, locked

**Validated by the owner on 2026-12-26.** In progress: Phases 1 and 2.

## Target

- `kouji-dev/orrery` is public and holds nothing personal, nothing about other projects, and no leftover local tooling
  in its files. Its history is published as it is.
- GitHub Actions is the only place that builds and releases. No release script runs on a person's computer, and
  Codemagic, Bitrise and CircleCI are gone.
- No secret is readable outside the job that needs it, and no release or deployment runs without the owner's approval.
- CodeRabbit reviews each change before it reaches `main`.

## Settled with the owner, 2026-12-26

1. **Names of the tools Orrery runs or connects to stay** (Claude Code, Codex, Copilot, Cursor, Pi, Gemini). Every other mention
   of another product goes, the site's comparison page included.
2. **The history is kept.** This repository goes public with its commits. Old commits therefore still show the personal
   email, home paths and other names that Phase 1 removes from the files. No commit is rewritten.
3. **The feedback address stays** the owner's own, for now.
4. **Windows signing waits for SignPath.** Certum needs a phone code at each release, so it cannot run on GitHub.
5. **The site moves to Cloudflare** (Phase 5), which amends decision 0041.

## Today, checked 2026-12-26

| Area | State |
|---|---|
| Secrets in the files, the open changes and the pushed history | None found, for about 16 key formats |
| Other products | About 250 files named one, over half under `harness/`: studies, comparisons, and tools Orrery runs or connects to |
| Personal | A home folder path in 5 files, a personal email in 3, one note about a client's Mac |
| Outside builders | Codemagic holds the updater key and a GitHub token; Bitrise holds a read-only deploy key; CircleCI has its app |
| GitHub | Two-factor on, one collaborator, workflows read-only by default. **No rules, no environments, any action allowed,** 6 secrets open to every workflow |
| Tests on GitHub | The last 6 runs failed, the latest at `cargo clippy` |
| Desktop build on GitHub | Written, never run |

## Decisions this changes

One new decision, 0043, amends: [0027](../decisions/0027-repositories-and-builds.md) (private; build allowance),
[0032](../decisions/0032-sdks-on-npm-and-crates-io.md) (stored tokens), [0033](../decisions/0033-ci-tests-run-on-main.md)
(no tests on pull requests), [0039](../decisions/0039-the-release-gate-runs-every-test.md) (the gate is local),
[0041](../decisions/0041-cloudflare-in-front-of-one-server.md) (site on Render). It replaces plan 19. It also allows one
exception to "an accepted decision is never edited": the names and personal details of Phase 1 are removed from them.

## Work

### Phase 1 · Clean the files

- [x] **Report before removing.** One list of every hit, each marked remove, reword or keep. The owner approves it, then
      it is applied.
- [x] **Other products.** Remove `harness/docs/audits/`, `harness/docs/research/` and the comparison page. Reword the
      decisions, plans, code comments and mockups that compare Orrery with another product. Keep the tools Orrery
      runs or connects to. The root README says once that Orrery is inspired by Pi and Claude Code.
- [x] **Personal.** Home paths, private addresses, the client's Mac, other local projects, and the personal email everywhere but
      the app's feedback address and its mockup.
- [x] **Local tooling.** Remove `.claude/skills/manual-testing/LOG.md`, `.claude/workflows/`, `docs/factory/` with
      `scripts/factory/`, and `TODO.md`, after moving anything still open into
      [plan 22](22-open-work.md). `CLAUDE.md` holds nothing about one
      person's machine.
- [ ] **Kept:** the commands that build and run Orrery from source (`orrery:build`, `orrery:dev`, `desktop:dev`). A
      contributor needs them; they release nothing.
- [x] Add `SECURITY.md` and `CONTRIBUTING.md`.
- [ ] Fix or state plainly the open weaknesses in `docs/security.md` §3.
- [x] A test (`scripts/public.test.mjs`, in `test.yml`) that fails when a home path, a personal email (the feedback address apart) or a removed name comes back.

### Phase 2 · Secrets

- [ ] (gitleaks on the pushed history: done 2026-12-26, 1,078 commits, 6 hits, all fake keys in tests.) Scan the files and
      the whole history with gitleaks and trufflehog, ignored local files included. Read by eye:
      `.env.example`, workflows, compose and Helm files, test fixtures, images and videos.
- [ ] Replace every credential an outside service has held: the GitHub token, and the npm, crates.io and Render keys.
- [ ] **The updater key stays.** Installed apps accept only updates signed with it, so changing it would cut them off. It
      moves to GitHub and leaves Codemagic.

### Phase 3 · Only GitHub builds

- [ ] Get `test.yml` green. This shows whether 14 GB of disk is enough.
- [ ] One workflow per product, started from GitHub: harness, desktop app, view extensions (new: a local script does it
      today), Cloud images. Each one tests, builds, waits for approval, publishes, then checks what is public.
- [ ] `test.yml` runs on pull requests and on `main`; the release runs the full list of decision 0039.
- [ ] Move what the workflows still take from `local-harness.mjs` into a shared file.
- [ ] A trial release of each product as a draft, installed on real machines.
- [ ] **Only then** delete `local-harness`, `local-desktop`, `local-views`, `local-linux.sh`, `mac-build`, `mac-ci.sh`, their tests
      and `package.json` commands, `codemagic.yaml`, `bitrise.yml` and `.circleci/`. Rewrite the `desktop-release` skill.
- [ ] Remove Orrery from Codemagic, Bitrise and CircleCI: their GitHub apps, tokens and deploy key.

### Phase 4 · Publish and lock, the same day

- [ ] Delete the logs of past runs (335) and the branches the owner does not keep (30): both become public otherwise.
- [ ] Read the 5 old pull requests, which become public too. Scan everything once more.
- [ ] **Owner: make it public.** Rules need a public repository, so they follow within minutes, before any secret is added:
  - `main`: only the owner updates it, no force push or deletion, tests must pass. Release tags: only the owner.
  - Actions: only GitHub's own and a named list, pinned to a commit; outside contributors always need approval.
  - Secret scanning with push protection, CodeQL, Dependabot, private vulnerability reports.
- [ ] Three environments, each needing the owner's approval and limited to `main` and release tags: `release`, `site`,
      `production` (Cloud). Secrets are entered there and never on the repository.
- [ ] npm and crates.io publish with GitHub's identity, no stored token. The token for `orrery-releases` is limited to that
      repository.
- [ ] Same checks on `orrery-releases` (already has rules) and `orrery-ade` (stays private; its three secrets go).
- [ ] CodeRabbit, once `main` is locked: the app on `orrery` only, and a `.coderabbit.yaml` that skips lockfiles, snapshots,
      `design/` and `videos/`. `CLAUDE.md`'s commit rule gains the pull request; `main` still moves by fast-forward.

### Phase 5 · After

- [ ] Mac: sign and notarize on GitHub, once the owner has joined Apple's program ($99 a year).
- [ ] Windows: apply to SignPath. Unsigned until then, as today.
- [ ] The site moves to Cloudflare, before any announcement: Render's free plan stops it, or charges, after 5 GB a month.
- [ ] Update `docs/deployment.md`, `go-live.md`, `docs-site/` and close plan 19.

## Who does what

Claude does the work with `gh`, and with `agent-browser` or `agent-desktop` where a page has no command.

| Only the owner | When |
|---|---|
| Validate this plan; approve the removal list | Start; Phase 1 |
| Sign in, and pass two-factor, on GitHub, npm, crates.io, Codemagic, Bitrise, CircleCI, CodeRabbit, Cloudflare | Phases 3 to 5 |
| Type or paste secret values; Claude never puts them in chat or logs | Phases 2 and 4 |
| Confirm just before: deleting logs and branches, going public, each deletion on an outside service | Phases 3 and 4 |
| Pay and pass Apple's identity check | Phase 5 |

## Risks and limits

- **Going public cannot be undone.** Copies survive a return to private.
- **With no local release path, a GitHub outage or limit stops releases.** The deleted scripts remain in the history.
- **"Excessive usage" can end free builds,** with no number given. A GitHub notice of 2026-12-01 on "upcoming platform
  limits" could not be read: read it before Phase 3 ends.
- **CodeRabbit asks for write access to the code.** The rules on `main` and tags are what contain it. It reviews 100 to 300
  files at most, and under 10 stars may need a comment to start.
- **The Cloud code becomes public under MIT:** anyone may host it, and sell it.
- **Published packages stay as they are.** Versions already on npm and crates.io cannot be cleaned.
- **A scan finds known shapes.** The removal list and a last read by the owner are the check for the rest.
- **Interrupted halfway:** nothing is public before Phase 4, and local releases work until the deletions in Phase 3.

## Depends on

- The Cloudflare DNS move of [plan 16](16-cloud-deployment.md), for the site only.

## Done when

- The removal list has no open line, and both secret scanners pass on the public repository's whole history.
- One approval on GitHub releases each product, and the installers run on a real Windows PC and Mac.
- No workflow or service outside GitHub can build Orrery, and no secret sits outside an environment.
- A push to `main` from anyone but the owner is refused; a test pull request shows a CodeRabbit review and passing tests.

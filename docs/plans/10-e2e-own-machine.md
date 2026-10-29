# 10 · End to end: your own machine through Orrery Cloud, Agent mode alongside

Asked by the owner on 2026-10-16: prove the whole path works before running it by hand.

## Target

One scripted run, then the same by hand:

1. Sign in to Orrery Cloud (GitHub in production; the run uses the magic link and asserts the GitHub
   redirect and callback).
2. **Add a machine**: Cloud walks the person through linking their own computer (the command to run,
   waiting, online). The run executes the shown `orrery node join` on an isolated node home.
3. **Agent defaults**: a provider set in Cloud (Gemini for this run) reaches the machine
   (platform decision 0007).
4. A session started from Cloud on that machine answers, streamed in Cloud web.
5. The ADE, signed in to the same Cloud, shows that session once (not once local and once relayed),
   with the same conversation; a message sent from either shows in both; a consent answered in one
   settles in the other (platform invariant 3).

## Rules for the run

- Fixture provider first; the real provider only once everything else passes.
- Real provider: `gemini-2.5-flash-lite`, `reasoning = "off"`, two short turns at most. The key is read
  from `.dev/secrets/gemini.env` (git-ignored); it is never written to a commit, a log or a fixture.
- Cloud instances: the fake Hetzner only (no charge).
- The node home is isolated; nothing touches the person's `~/.orrery`.

## Work

- [x] The run: `cloud/web/e2e/own-machine.spec.ts` starts Cloud (fake Hetzner) + relay + the dev server,
      installs `orrery` (built `--features providers`) into an isolated HOME with the real `install.sh`
      from a local release, runs the join exactly as Cloud shows it, approves the code on the page its
      link opens, `orrery node up` (without `--install`), and checks steps 1–5 with a second **web**
      client; plus booking an instance on the fake Hetzner up to its join token. Fixture pass green.
- [x] Windows: test `A2w` runs the shown `irm …/install.ps1 | iex` against a local zip + manifest (sha256
      checked) into an isolated dir with `ORRERY_NO_PATH=1`; `orrery.exe --version` runs; the user PATH and
      real `~/.orrery/bin` are asserted unchanged. Skipped off Windows.
      Not done: the ADE (CDP) as the second client.
- [x] The booked instance boots, joins itself and is online (2026-10-16, `OWN_INSTANCE_BOOT=1`, Docker
      Desktop; helpers in `cloud/web/e2e/instance-boot.ts`): the fake Hetzner boots the user data in a
      systemd + cloud-init container (`orrery-ubu-cloudinit:24.04` + a throwaway CA); cloud-init installs a
      Linux `orrery` with the real `install.sh` from a local **https** release (install.sh takes plain http
      from loopback only), pulls the glibc stand-in from a local registry, joins with the one-time token.
      Passed in 3.9 min: creating → installing → joining → ready in 45 s, the page's five steps done;
      cloud-init done, `orrery-node` active, join file shredded; listed online under Machines; a fixture
      provider set in Cloud for that machine reached its config; a session started from Cloud web on it
      answered, its container running on the server. Every container/volume/image is labelled and removed.

          ORRERY_OWN_MACHINE=1 OWN_INSTANCE_BOOT=1 pnpm -C cloud/web exec playwright test e2e/own-machine.spec.ts -g "C ·"
          # OWN_LINUX_BIN=<linux orrery> skips the Docker build (volume orrery-stack-target)

      Found: the web dev server must listen on 127.0.0.1 with Vite's host check off for a booted server
      to reach the cloud URL (`localhost` binds ::1 on Windows); the registry must be published on all
      interfaces (Docker Desktop's engine cannot push to a 127.0.0.1-only port).

          ORRERY_OWN_MACHINE=1 pnpm -C cloud/web exec playwright test e2e/own-machine.spec.ts
          ORRERY_OWN_MACHINE=1 E2E_GEMINI=1 …   # E2E_GEMINI_MODEL=… to override the model
- [x] Cloud: the "Add a machine" walkthrough for one's own computer (command per OS, copy, waiting,
      online, what to do when it does not come online). A machine is online only once its node
      heartbeats (`node join` alone no longer shows it online).
- [x] ADE: a session of a machine that is this machine is listed once (local), not again as relayed (6ac2f9b).
- [x] Live, fixture provider (2026-10-16): the running dev ADE as the second client. `pnpm -C cloud/web
      dev:stack`; the dev ADE signed in (Settings → Orrery Cloud, device code approved on `/pair`); its node
      (`.dev/orrery-home`) joined with `orrery node join` as Cloud shows it and run with `--provider fixture:…`.
      A session started from Cloud web is listed once in Agent mode (local), same transcript with the
      person's message on the right; a message sent from the ADE shows in Cloud web; its consent answered in
      Cloud web settled in the ADE.
- [x] Live, Gemini (2026-10-16), by hand through the UIs on the running dev stack: Machines shows
      VECTORGP66 online; key typed in Providers (masked, `••••` + last 4 shown back), Agent defaults
      gemini / `gemini-3.1-flash-lite` / reasoning off saved; a session from Cloud web on
      `gperf/repo` answered PONG; listed once in ADE Agent mode (local), same transcript, person's
      message on the right; PING sent from the ADE answered in both. 2 turns, 218 in / 3 out tokens,
      $0.000058 (both clients show $0.0001; per turn $0.0000; ctx 0%). Found: `providers.default` typed
      on the node (`ollama`) was kept over Cloud's (decision 0007 §4) with no word anywhere — Cloud
      says "Save to every machine", the node logs nothing; removed by hand, the next 5-min poll
      delivered it (no restart needed). Cloud web's session header shows the node's `--workspace` and
      its branch (`.dev/orrery-home · feat/harness_claude-0917`), not the session's repo/worktree.
- [x] The three found live, fixed (harness decision 0054, 2026-10-16): the node's heartbeat names the
      delivered keys its own layer overrides (names only) and logs it once per change with the way out;
      Cloud web says "`VECTORGP66` overrides `providers.default` locally — remove it there, or `orrery
      config unset providers.default`" beside the agent defaults / the provider and on the machine's page.
      A Cloud save already hinted the node through the relay (the 5-min wait was the hand removal); now a
      hand edit of the node's `config.toml` fetches at once too (2 s look). A session on a repo names the
      repo and `agent/<session>` in its banner. Tests: `tests/cloud.rs` (override + hand removal),
      `tests/node_sessions.rs` (banner), cloud `production.rs` (heartbeat `overrides`), web
      `e2e/overrides.spec.ts`, `e2e/real-stack.spec.ts` steps 3b and 5.
- [x] The chat's `you`: the ADE passes the signed-in Cloud account's name (else GitHub login, else email;
      `cloud_me` → `GET /me`), else the OS user (`os_user_name`); Cloud web passes the account's
      (`CloudStore.youName`). The avatar beside the person's messages shows the initial.
- [x] GitHub sign-in through the real GitHub login: **pass.** On the dev Cloud (`cloud/web/.dev`), the
      owner signed in with GitHub on 2026-10-14 18:22 UTC: an OAuth state was issued (18:22:05), the
      callback created the account `najih.driss73@gmail.com` with `github_id` 22368199 / login
      `kouji-dev` and its web token (18:22:06). That session is the one the live run (step 1) used and
      is still in use (last used 2026-10-16 16:00 UTC); VECTORGP66 is joined to that account
      (2026-10-16 13:09 UTC). The redirect (303 to github.com, the app's client, the callback
      `http://localhost:4310/api/v1/auth/github/callback`) checked again on 2026-10-16. Found: the
      evidence is in the database (`accounts`, `oauth_states`, `tokens`); `stack.log` is rewritten at
      every restart, so a grep of it alone missed it.
- [ ] Harness: the context meter knows the Gemini models in use.
- [ ] Passed, fixture and Gemini; then handed to the owner to run by hand. Fixture: passed
      2026-10-16. Gemini (2026-10-16): steps 1–4 pass; both turns refused by Google —
      `gemini-2.5-flash-lite` "is no longer available to new users" (0 tokens). Pick a model, then
      rerun with `E2E_GEMINI_MODEL`. Found: a node already running does not take a provider delivered
      later (the run restarts it; `OWN_NO_RESTART=1` shows it).

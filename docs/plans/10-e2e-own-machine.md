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

- [ ] The run: a script that starts Cloud + relay, drives Cloud web (Playwright) and the dev ADE (CDP),
      joins a node, and checks steps 1–5; fixture pass, then a Gemini pass.
- [ ] Cloud: the "Add a machine" walkthrough for one's own computer (command per OS, copy, waiting,
      online, what to do when it does not come online).
- [ ] ADE: a session of a machine that is this machine is listed once (local), not again as relayed.
- [ ] Harness: the context meter knows the Gemini models in use.
- [ ] Passed, fixture and Gemini; then handed to the owner to run by hand.

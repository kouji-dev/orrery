# Permissions and trust

## Trust

- [ ] A new folder, bare `orrery` → asks "Do you trust this workspace?"
  (1 yes / 2 no, default no); no → runs on the user config alone.
- [ ] `trust grant <path>` / `trust list` / `trust revoke <path>`.
- [ ] Untrusted: a workspace `orrery.toml` setting is ignored and every
  command warns.

## Consent

Rule for all of these: `ask = ["write(./docs/**)"]` in a `[permissions]`
table (user layer), fixture provider `tool-call-write-docs.jsonl`.
Automated: `python scripts/consent.py --bin <orrery.exe>
[--cols 40 --mono] [--expiry]`.

- [ ] A write into `docs/` → consent bar above the input: who, the rule, the
  resolved target, `60 s left`, and `y` allow once, `a` allow always, `n`
  deny, `d` deny always, `e` explain (two answers a row at 40 columns, the
  countdown its last row, `[permission]` in mono).
- [ ] A command longer than the window → `rows 1-8 of 41`; `y` does nothing
  until `↓` has shown its last row; `n` denies at once.
- [ ] The file is not written while the bar is up.
- [ ] `y` → written, run finishes, bar gone.
- [ ] `a` → written; the next write into `docs/` asks nothing.
- [ ] `n` (or Esc, which also stops the turn) → not written, the model gets a
  denial value, run continues.
- [ ] `d` → not written; the next write into `docs/` is refused without
  asking.
- [ ] Type a word while the bar comes up → every letter is in the message, the
  bar says `tab answer · or carry on`; `tab` then `y` answers, `shift+tab` goes
  back to the message (decision 0199).
- [ ] No key for 60 s → the bar goes and a toast says `denied — no answer in
  60 s`; the run continues.
- [ ] Two writes in one turn → one bar at a time.
- [ ] Sub-agent asking → `sub-1 wants — …` (needs the agent scenario).
- [ ] `run -p` (default) → denied at once, exit 4, no hang.
- [ ] `run -p --consent always` → written, no prompt; `--consent once` under
  `run` → denied at once naming `no attached client can answer consent`.
- [ ] `consent = "always"` in the config does the same as the flag; a managed
  `consent = "never"` beats `--consent always`.
- [ ] `serve` + `attach --ui json`: `orrery.consent.request` arrives; POST
  `consent.answer` settles it; `orrery.consent.resolved` follows. Nothing
  attached → denied at once.
- [ ] Who may answer (decision 0041 §2, plan 36): every client draws
  `consent` (a client that does not is refused at install and attach). One
  that also holds the `consent` grant is asked; one without the grant has the
  ask denied at once (`… does not hold the consent grant`), nothing waits for
  the deadline. An HTTP client that declared nothing at attach
  (`GET /events?client=&draws=`) cannot answer either.
- [ ] A managed `[ui] refuse_grants = ["consent"]` (`managed.toml`) takes the
  grant from every client: the same denial, naming `managed`. The key in
  the user layer does nothing.
- [ ] `shift+tab` cycles the permission mode; footer shows it.

## Explaining

- [ ] `permissions explain "read(./notes.txt)"` → Allow, naming the rule and
  file.
- [ ] `permissions explain "net(domain: example.com)"` → Deny, "no rule".
- [ ] `ledger -n 20` → what was asked, decided, by which rule.

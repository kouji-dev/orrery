# Permissions and trust

## Trust

- [ ] A new folder, bare `orrery` → asks "Do you trust this workspace?"
  (1 yes / 2 no, default no); no → runs on the user config alone.
- [ ] `trust grant <path>` / `trust list` / `trust revoke <path>`.
- [ ] Untrusted: a workspace `orrery.toml` setting is ignored and every
  command warns.

## Consent

- [ ] A write with consent on → consent bar: `y` once, `a` always (next write
  asks nothing), `n` deny (model gets a denial value, run continues),
  `e` the whole request.
- [ ] `shift+tab` cycles the permission mode; footer shows it.
- [ ] `--consent <mode>` on the command line does the same for one run.

## Explaining

- [ ] `permissions explain "read(./notes.txt)"` → Allow, naming the rule and
  file.
- [ ] `permissions explain "net(domain: example.com)"` → Deny, "no rule".
- [ ] `ledger -n 20` → what was asked, decided, by which rule.

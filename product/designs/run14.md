# Run 14: a setting you write counts, or Orrery says it does not

Items: `Fmy5p920bhv` (big, P2), `Fmy5p9266tb` (P2, bug).

**Look first at** `orrery-config/src/keys.rs`, the one table of keys, then start `orrery` with `modle = "x"` in `config.toml`: it says the line and "did you
mean `model`".
**Take it out again:** revert the run's commit. No file changes its form. Nothing is stored.

## 1. Problem

Someone writes `modle = "opus"`, or `maxUsd = "3"` with quotes. Orrery starts, says nothing, and runs on another model or with no limit at all. `docs-site/use/config.md`
promises the opposite: "a misspelt key or a value of the wrong type fails at load". Only six tables keep that promise today.

- **Who:** everybody who writes the file by hand or with `orrery config set`, and those who copy a setting from a page or another tool.
- **Limits:** no false warning, ever: one teaches people to ignore them all. A newer file has to open in an older Orrery. No work at the start that a person feels.
- **Done:** for every key Orrery itself defines, a wrong name is said with its file, line and nearest name, and a wrong type is refused with its line.
  `config set` and `config explain` say the same. A number works where a number is meant.

## 2. Patterns found (checked 2026-12-28)

| Candidate | What it is | Fits | Does not |
|---|---|---|---|
| Warn on unknown, as Cargo | [Cargo's manifest](https://doc.rust-lang.org/cargo/reference/manifest.html): "unused manifest key" is a warning, `package.metadata` is free | an older version opens a newer file; known free places | Cargo learns the names from its types; ours are read by name in 40 places |
| Refuse unknown | what our `limits`, `budget`, `agents` tables and `orrery-runner`'s `environment.toml` do; [OpenCode](https://www.developersdigest.tech/errors/opencode/config-invalid-error-unrecognized-keys) for its whole file (third-party page) | nothing missed | an older Orrery would refuse a newer file, a shared project file stops everybody |
| A published JSON schema | an editor marks the mistake | helps while typing | nothing at the start, a second list to keep right |
| Record which keys were read | exact by construction | no list | a key read later, or only by a node, is a false warning |

Chosen: Cargo's rule with a table of our own. A schema can be made from that table later. In our code: `nearest` in `orrery-runner/src/manifest.rs`,
`manifest.notes` (printed once by `narrate`), the strict checks in `validate.rs`.

## 3. Impact

- `orrery-config`: new `keys.rs`; `validate.rs`, `explain.rs`, `edit.rs`, `lib.rs`. `orrery-harness/src/config.rs`: `setting_text`. `orrery-cli-core`: `config set`,
  `config explain`, the start of the full screen. `orrery-ext-provider-ollama`: a context size it cannot use. Docs: `use/config.md`, `reference/config-keys.md`.
- **Levels and decisions:** 0003 (config is the setup) is kept and made true. No invariant moves. The page already promised the messages. A node that refuses sessions on settings that do not read changes 0052 §4: decision 0203, proposed.
- **Breaks:** a budget or a price of the wrong type stops the start, as a misspelt budget key does today: a limit the person thinks is there must not be absent.
  It is said in the change list. Every other wrong value is a note, and Orrery starts.

## 4. Options

| 1 to 5 | Solves | Fits | Speed | Safe | Simple | Undo | Sum |
|---|---|---|---|---|---|---|---|
| A. One table, a note for a name or a type, refuse only broken limits | 5 | 5 | 5 | 5 | 4 | 5 | 29 |
| B. One table, refuse both | 5 | 3 | 5 | 4 | 4 | 4 | 25 |
| C. Typed structs with serde for the whole file | 5 | 2 | 5 | 4 | 1 | 2 | 19 |
| D. Top-level names only | 2 | 5 | 5 | 4 | 5 | 5 | 26 |

**A.** Refusing every wrong type was the first choice. It fell in the attack: a node with a dormant `model = 3` would not come back after an update, and one bad value
sent by Cloud would stop every machine of the account. The cost is a list that has to follow the code. Two tests hold it: every key on the reference page is in it, and every sample in the docs gives no note.

## 5. The table

`keys.rs`, `const KEYS: &[(&str, Kind, Profile)]`.

- A pattern is dotted words; `*` is one free name, a last `**` is a free table: nothing below it is judged. It is matched on the path's parts, never on text with quotes.
- Kinds: `Text`, `Words(&[..])` (`consent`), `Whole`, `Number` (whole or decimal), `Flag`, `Texts` (a list), `Any`. Written from what the reader takes, not from
  the page. In doubt `Any`: `session.*`, `node.*` (their readers have good errors), `skills.install`.
- A path under `profile.<name>` is looked up without the two, among the keys a profile may set, then among those only a profile has.
- Tables with their own check of names keep it and their messages: `budget`, `limits`, `views`, `permissions`, `windows`, `agents`. They are free here.
- Free: `extensions.*.**`, `providers.*.**`, `mcp_servers.*.**`, `skills.*.**`, `prices.**` (its own check), `keys.*`, `roles.*`, `singleton.*`, the old `provider.**`,
  `ui.*.**` (a retired table has its own error).
- Real, and on no page: `retry.baseMs`, `maxMs`, `jitter`, `handoff.via`, `node.image`, `node.orrery_binary`, `node.workspaces`, `node.k8s.*`, `cloud.retention.days` (Cloud
  sends it), `profile.*.audit.sink`. Written by `orrery init --profile` and read by nobody: `profile` as a text, `interceptors`, `subagents`.
- **An empty table** is a leaf after the merge (`config unset` leaves `[budget]`). It is silent when any pattern goes on from it.
- **A wrong table name** is said once, at the shortest part nothing knows: `[retri]` with three keys is one note.

## 6. What a person sees

On stderr, once, through `manifest.notes` and `narrate`; in the full screen and in a session of a node, one panel in the thread:

```text
warning: ~/.orrery/config.toml:3: nothing reads `modle`; did you mean `model`?
warning: ~/.orrery/config.toml:7: `retry.maxAttempts` takes a whole number, so what is written there is not used
warning: .orrery/config.toml:9: a profile does not set `ui.motion`; write it outside `[profile.fast]`
```

- No near name: "nothing reads `x`". At most five, then "and 4 more". A note has the name and never the value: it can be a secret.
- `orrery config set modle x` writes nothing, exit 2, with the near name. **Decided:** it refuses, unlike the validator's advice: a person is there and types one key.
  Only the key being set is judged, so a file with two mistakes can be repaired. A key of a newer Orrery is written by hand.
- **`config set` follows the table's kind,** not what the file holds: `config set budget.maxTurns 40` repairs `"40"`, `2.5` may follow `2`, and `config set model 3` writes a text.
- `orrery config explain modle` shows the value and its line, and "nothing reads this key" instead of "in force".
- `--json` keeps stdout clean. An untrusted project's files are not read, so nothing is said of them. No key is taken; the panel wraps at 80 and 40 columns.

## 7. Numbers and prices (`Fmy5p9266tb`)

- `setting_text` turns a whole number into text at any depth. A decimal too: no provider setting is a price. A list at the top level stays the host's.
- **Budget:** a value that is no number, or below zero, is refused with its line, bare, under a profile and in `agents.*.budget`.
- **`prices`**, on the merged values, since one layer may set the input and another the output: whole numbers from 0, both `inputPerMillion` and `outputPerMillion`.
  Anything else is refused with its line. For a decimal: "prices are in millionths of a dollar: for $0.50 write 500000". Matched on the last part, so an unquoted
  `[prices.claude-4.5]` goes on working.

## 8. When something fails

- **The table misses a key we read:** a false warning. The two tests and an attack by a fresh agent are there for this; the note stops nothing.
- **A key of a newer version:** a warning, the rest works.
- **Two layers set the same wrong key:** each line is said, since each file has to be corrected.
- **A running node** whose file becomes wrong refuses new and resumed sessions with the file and the line, as it already did for a session in a folder.
- **A huge file:** each key is matched once against about 150 patterns. The nearest name is worked out only for unknown keys.
- **Control characters** in a key's name are replaced before it is shown.

## 9. Tasks

1. `keys.rs` with the table, `judge`, `nearest` (moved from the runner, which uses it) and its tests.
2. `validate.rs`: budget types and prices. `lib.rs`: the notes. `explain.rs`. `edit.rs`: kinds in `set_key`.
3. `setting_text`; `config set`; the panel. The starter of `orrery init` says `consent = "ask"`, a word nothing reads: `once`.
4. Docs, change list, `patterns.md`, the clip `config-init-error` checked.

**Left out, each its own idea:** the layer that may set a key (`registry.autoUpdate` in a project is ignored without a word), Ollama's error for a size it cannot use,
a schema for editors.

## 10. Targets

- Tests: each kind right and wrong; unknown at the top, in a table, a whole table, under a profile; an empty table; free tables silent; six notes; no value in a note;
  every key of the page's `config.toml` sections; every sample in `docs-site` that is a `config.toml`; what `orrery init` writes; `config set` refuses and leaves the
  file as it was, repairs a wrong type; `contextLength = 32768` reaches the provider; a price as text, as a decimal, without output, from two layers; a budget as
  text and below zero; the real program in both modes.
- Speed: a load of a file with 200 keys grows by less than 1 ms.
- Security: no value in any note.

## 11. Way back

Revert. In between, a warning can be ended by removing the key: nothing reads it.

## 12. As built

**After the review:** an empty `[skills]` or `[extensions]` is silent; a typo beside free names (`ui.moton`) gets its near name; a budget or price that is
no table, has a table below it or does not fit is refused too; a limit Orrery Cloud sends that cannot be read is left out, and the rest of
the delivery is written; a session whose profile is there
and wrong is not resumed without it, one whose profile is gone still is; a profile's `maxUsd` wins over a `maxMicroUsd` outside it; text from a file
is cleaned before it is shown; `explain` marks each value for what it does.

**Look at first:** `orrery-config/src/keys.rs`, then `docs-site/use/config.md`, "Mistakes fail loudly".

Different from the design, and why:

- The panel in the thread goes with the first message, as the welcome does. On the real screen it stayed under every answer.
- A node refuses sessions on settings that do not read, for every kind of session. **This changes decision 0052 §4: decision 0203, proposed.** This run refuses more files, so going on with the node's older
  settings would have happened more often.
- A name longer than 80 characters is cut in a note, and `nearest` skips names of another length. A name of 100,000 letters took over a second.
- `config explain` has `unused` in its `--json` too.
- `providers.*.**` and the like are known as a whole table only when written inline: `config set mcp_servers.gh '{ command = "gh" }'` works,
  `config set budget 5` is refused.

**Files:**

- Keys (`Fmy5p920bhv`): `orrery-config/src/{keys,lib,explain,edit,merge,provenance,error}.rs`, `orrery-runner/src/manifest.rs`,
  `orrery-cli-core/src/{flows,session,view}.rs`, `orrery-cli-core/src/cmd/{config,init}.rs`; tests `orrery-config/tests/keys.rs`, `orrery-cli/tests/{config_set,serve}.rs`;
  board `design/harness/harness.dc.html` (`settings-40`).
- Numbers and prices (`Fmy5p9266tb`): `orrery-config/src/validate.rs`, `orrery-harness/src/config.rs`.
- Node: `orrery-node/src/cmd/node.rs`, `orrery-cli/tests/node_sessions.rs`.
- Docs: `docs-site/use/config.md`, `docs-site/reference/config-keys.md`, `harness/CHANGELOG.md`, `product/patterns.md`.

**Measured** (optimised build): 200 right keys 0.26 ms beside 0.67 ms for reading them; 200 wrong ones 3.7 ms.

**Seen in the real program** at 100, 80 and 40 columns, in `run -p`, and by a client of `orrery serve`.

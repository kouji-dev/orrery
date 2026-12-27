# 0198 · An allowed command is allowed in the workspace

**Status.** proposed · written by the builder loop (run6) with the change that acts on it; its row in the decision
index is added when the maintainer accepts it
**Date.** 2026-12-27
**Amends.** decision [0132](0132-a-shell-command-is-asked.md) §2 (what `allow = ["spawn(git *)"]` allows) and decision
[0041](0041-consent-as-built-and-who-answers.md) (what "allow always" covers)

## Context

- The agent chooses the folder a command runs in. No rule and no question saw it.
- With `allow = ["spawn(git *)"]`, `git` ran in any folder of the machine, and with it the programs that folder's git
  settings name. Reproduced with the real program.
- A line with `<` read any file into an allowed command. `>` was already caught.

## Decision

1. **An allow that names a command holds in the workspace** and the folders in it, links followed.
2. **Elsewhere, a rule names the folder:** `spawn(git *, param:cwd=<path>)`, a path as in a `read` rule. `spawn(*)`
   still allows every command everywhere.
3. **A deny and an ask hold in every folder**, and can name one with the same term.
4. **The person sees the folder.** The question and the refusal begin with it when it is outside the workspace.
5. **"Allow always" is kept for the rule and the folder**, "deny always" for the rule.
6. **`<` counts as a redirect**, so only `spawn(*)` allows such a line.

## Consequences

- A narrow allow used in a second project now refuses there; the message gives the rule to add.
- `orrery permissions explain "spawn(git log, param:cwd=../lib)"` answers what a run does.
- A network or device path is refused as a command's folder, whatever the rules say, unless the workspace itself is on
  that drive.
- Limits: a command that names another folder in its own text (`git -C ../lib`) is covered as before, since a rule
  matches text. An extension's own machinery (0132 §8) is not asked about its folder under the default rules.

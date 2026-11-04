---
name: manual-testing
description: Step-by-step manual test checklists for the Orrery harness — every client (ratatui, Ink, json), provider (fixture, Gemini, Ollama), extension and flow, in interactive and non-interactive mode. Use when asked to manually test, smoke-test, verify a feature by hand, prepare a test session, or after a change that alters what a person sees or types (then update the matching checklist in the same change).
---

# Manual testing — Orrery harness

Predefined, repeatable steps for testing the real `orrery` binary by hand (or
driving it through ConPTY). Each checklist says **what to do** and **what you
should see**. Automated tests prove the pieces; these prove the product.

## How to use

1. **Setup once per session:** [checklists/00-setup.md](checklists/00-setup.md)
   (build, binary path, providers, the Ink client). Every checklist assumes it.
2. **Pick the area** from the index below and walk its steps in order. Each
   step is `- [ ] action → expected`.
3. **Record the run** in [LOG.md](LOG.md): date, commit, client, provider, and
   what failed, as `area/step: what happened`. A failure that is a known bug
   gets its step marked `⚠ known: …` in the checklist, with the date.
4. **Paid providers** (Gemini, Anthropic): only when the person asked for
   them. Claude never runs a paid model on its own — use the fixture or
   Ollama for anything Claude drives.

## Keeping it current — the rule

A change that alters what a person sees, types or configures updates the
matching checklist **in the same change**: a new command, key, flag, config
key, surface, extension, or a changed message. A new extension gets a section
in `extensions.md`; a new client gets its own checklist, copied from
`clients-ratatui.md` (the reference client). Steps that no longer apply are
deleted, not left to rot. Say in the reply which checklist was updated.

## Index

| Checklist | Covers |
| --- | --- |
| [00-setup.md](checklists/00-setup.md) | Build, binary path, providers (fixture / Gemini / Ollama), registering the Ink client |
| [clients-ratatui.md](checklists/clients-ratatui.md) | The in-binary TUI: banner, onboarding, prompt, dock, keys, overlays, themes, resize, colourless |
| [clients-ink.md](checklists/clients-ink.md) | The Node/Ink TUI: the same contract, plus what is Ink-specific (launch, Node probe, standalone attach) |
| [non-interactive.md](checklists/non-interactive.md) | `run -p`, `--json`, the stdin pipe, exit codes, `serve` + `attach`, `replay` |
| [providers.md](checklists/providers.md) | `/providers`, `/model`, `providers add/status/remove`, keys and variables |
| [runs-agents.md](checklists/runs-agents.md) | Steer / queue / cancel, sub-agents and the agents panel, caps, `--continue` / `--resume` |
| [extensions.md](checklists/extensions.md) | Every built-in extension: tools, git, lsp, theme, subagents, workflows, memory, skills, MCP, Node extensions |
| [macos.md](checklists/macos.md) | The proof on a Mac: install, the first run that used to hang, the terminal, launchd, the site |
| [permissions-trust.md](checklists/permissions-trust.md) | Trust, consent bar, `permissions explain`, ledger |

## Scripts

Drivers for the real TUI through ConPTY (`pip install pywinpty pyte`), each
printing `PASS`/`FAIL` per step and keeping every screen:

| Script | Drives |
| --- | --- |
| [scripts/consent.py](scripts/consent.py) | `permissions-trust.md` Consent: once / always / deny / never / queued / expiry — `--ui rat\|ink\|both`, `--cols`, `--mono`, `--expiry` |
| [scripts/attach_picker.py](scripts/attach_picker.py) | `non-interactive.md` / running-locally §12: `orrery attach <url>` on a node holding no session — picker, `new`, a second terminal joins, `q`, `-p`/`--json` refusals — `<orrery.exe> [cols]` |
| [scripts/mark.py](scripts/mark.py) | `clients-ink.md` §E: the banner and status mark in Ink — pixel (100 / 40 columns), mono glyph, forced Sixel and Kitty bytes, `ORRERY_GRAPHICS=none` |
| [`scripts/stack/walkthrough.py`](../../../scripts/stack/walkthrough.py) | The whole platform: real `orrery-cloud` + `orrery-relay` + a joined node (`scripts/stack/up.ps1`), consent held and answered across four terminals, git commit/push asks, a container session hibernating and resuming — `host` / `container`; results in `docs/stack-walkthrough.md` |
| [scripts/sub_agents.py](scripts/sub_agents.py) | `runs-agents.md` §B6: three sub-agents, talk to main, indicator, a view, steer, stop from `/tasks` — `--ui rat\|ink\|both`, `--cols`, `--mono` |

## Conventions

- `$orrery` is the binary from setup; commands are PowerShell.
- **Builds and binaries live in the shared target folder**,
  `C:\Users\narut\AppData\Roaming\com.kouji.orrery\worktrees\.cache\cargo\orrery-838ed4c6\target`
  (`$env:CARGO_TARGET_DIR`, set in setup step 1). Never build into or run
  from `<worktree>\target`; a script's default binary is
  `$CARGO_TARGET_DIR\debug\orrery.exe`, else that folder. Extensions are
  not there: they load from `$HOME\.orrery\extensions` (decision 0069).
- **Parity:** every step in `clients-ratatui.md` marked `[both]` must also
  pass in Ink. A difference is a bug in one of them (the UI contract, decision
  0007), unless the step says otherwise.
- Test at **80 and 40 columns** and with `NO_COLOR=1` where a step says
  `[narrow]` / `[mono]`.
- Never kill a stuck `orrery` by image name — by PID only, one you started
  (see the global rules). The installed app shares the image name.

# 0213 · The app asks the person's own agent, and writes lines with it

**Status.** proposed
**Date.** 2026-12-31
**Amends.** 0210 (no model is asked for a line)

## Context
A folder nobody described shows a path, and a session with no title shows nothing. The person already has an agent
installed and signed in. Asking a model with a key of Orrery's was weighed and left: it needs an account, and the text
would go to one more company. The card asks for one service that extensions and Threads use later.

## Decision
1. **One door, text in and text out.** `ask_agent` in the app's host starts the CLI, waits, reads the answer and writes
   the record. Today only the app's own lines go through it.
2. **Off until a yes.** `[new-session.ask]` in the person's `config-ade.toml` names no agent by default, and with none
   nothing starts. The first press on **Use my agent** says what is sent, to which company, and what pays.
3. **What is sent:** for a session its first prompt and its last answer; for a folder the start of its readme and the
   first prompts of up to 5 sessions. The app masks keys it knows by shape, and the home folder.
4. **The person's sign-in pays, or their key.** Orrery holds no key and reads no sign-in. When a variable makes the CLI
   bill a key or another service, the dialog names the variable. No other agent is tried when the one named fails.
5. **The agent has no tools.** The launcher's `[provides.launchers.ask]` gives the arguments that turn them off; the
   program is always the launcher's own `command`, in an empty folder, without Orrery's variables. The text goes in on
   standard input and is called data in the instruction.
6. **A repository's file has no say.** Its `[new-session.ask]` is ignored, a launcher of its extension is never asked,
   and no line is written for the folders and sessions it sets.
7. **Written lines stand after the person's own,** and never over one. They are kept in `state/lines.json`, not in the
   config: `[[folders]] ask = false` is the only choice a folder saves.
8. **The conversation's words come from the CLI's hooks.** `terminal.notify` takes `prompt` and `answer`,
   `terminal.said` gives them back to whoever may attach to the terminal. The window's JavaScript and views are refused
   it.
9. **Views, extensions and agents cannot ask.** That needs a permission of its own, a limit for each and a question to
   the person, in a later decision.
10. **Bounded:** 32 KB a question, 16 waiting, one program at a time, 60 seconds (5 to 300), and a pause of 10 minutes
    after 3 failures in a row.

## Consequences
- Text of a session on another machine leaves that machine, and text of any agent's session goes to the company of the
  agent that writes. The dialog says both.
- Only `claude-code` ships an `ask`, and only its hooks give the prompt and the answer: no other agent's session gets a
  line.
- A launcher of a third party says itself that it answers without tools. Orrery cannot check it, and says so.
- Masking knows shapes: a password in plain words goes through.
- An answer is a model's text. It is cleaned to one line and never stands beside a question that waits for the person.
- A launcher with `ask` is refused by an older Orrery (its keys are closed); `[new-session.ask]` is ignored by 0.30.21,
  with a notice.
- Closing the app ends the program it asked. After a crash it runs to its end, except on Windows, where it ends too.
- Desktop only: folders and their lines exist nowhere else.

## Open questions
**Anthropic's terms.** Their legal page does not let a third party route requests through a plan's sign-in for its
users, and a question through Claude Code counts against the plan. The user decides before a release switches this on
or offers it: until then it stays off and nothing in the app proposes it. Asking from a view or an extension. Who uses
the `intelligent` kind of work. Agents beside Claude Code.

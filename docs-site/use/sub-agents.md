---
title: Sub-agents
section: Use
order: 5.8
---

# Sub-agents

The agent can start others for part of the work: "review this in three sub-agents". Each has its own conversation and turn
limit. The main agent does not wait for them, and you can go on talking to it.

## Your own agents

An agent is a Markdown file in `.orrery/agents` (this project) or `~/.orrery/agents` (everywhere). `/agents create <what it is for>`
writes one with you. Its `context:` line says what it starts from:

| `context:` | It starts with |
|---|---|
| `summary` (default) | A short brief written from the conversation so far. |
| `fork` | The whole conversation, up to the message that led to it. A summary made by compaction before it counts. |
| `fresh` | Its task only. |

## What comes back

- **A report, always.** It joins the main agent's work in progress, or starts its next turn when it is idle.
- **A long review is not lost.** A tool call that waits for an agent ends after five minutes (`budget.toolTimeoutMs`). The agent goes on, the main
  agent is told so, and the report arrives when it is done.
- **Out of turns, or stopped by an error:** the report has what it found so far, and says that a message continues it.

## Write to one, stop one

- Open it in the terminal with ↓ and type. A working agent reads it at its next step. An idle one, one out of turns and one that failed start
  again with it.
- Stop one in `/tasks`. Only you can continue an agent that was stopped: open it and write to it. Another agent's message is refused, with who stopped it.

## Limits

- Esc stops the main agent and every sub-agent, and none of them reports.
- An agent that spent its token or money limit is not continued. Start a new one. Orrery forgets this when you quit and resume the session.
- Each message that continues an agent gives it its number of turns again. Its token and money limits are not renewed.
- An agent can be continued while the main agent or another sub-agent works. Once all are done, it is gone.
- To continue an agent whose own parent was stopped, write to the parent first.
- A `fork` does not see the message that started it, nor other calls made in that message.
- A `fork` made before 0.6.0 reads its conversation in the right order, but not the summary its parent had, until it makes its own.
- An extension that starts an agent to wait for it, and is cut or stops before it waits for any, leaves that report unread.
- A sub-agent that is out of turns or was stopped does not get the reports of the agents it started. Open them to read what they found.
- When an extension's router sends your message on to an agent you stopped, it is refused: write to that agent yourself.
- An extension hands the report over from version 0.6.0 of its SDK on (`orrery-ext-sdk`, `@getorrery/ext`). With an older one the report of a call cut at its
  limit is still lost: update the extension.

Limits on how many and how deep: [configuration keys](../reference/config-keys.md#agents-and-sub-agents). For an extension:
[`ctx.agents`](../extend/first-extension.md).

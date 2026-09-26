# Internal agent tools

Generated from `orrery-agents/src/tools.rs` by `AgentTools::reference_markdown`; a test fails when this file and the code disagree. Decision [0008](../decisions/0008-run-and-agents.md) §4.

Every agent gets these tools. A harness cannot replace or redefine them, but they pass the policy like any tool, and one that cannot apply is not offered: an agent alone in its run sees none of them.

Put `{{agent_tools}}` in a `systemPrompt` to include this list in the prompt.

| Tool | Offered to | Does | Arguments |
| --- | --- | --- | --- |
| `agent_done` | sub-agents | Finish your task. `summary` is what your creator (the agent that started you) is told. End your turn after calling it. | `summary` |
| `agent_fail` | sub-agents | Give up on your task, saying why. Your creator is told. | `reason` |
| `report` | sub-agents | Send your creator a message; it reads it after its current step. | `message` |
| `send_message` | any agent, once the run has more than one | Send another agent in this run a message. mode: steer (its next step), queue (after its current task) or inject (context, no wake). | `message`, `mode`, `to` |
| `ask` | any agent, once the run has more than one | Ask another agent a question and wait for its reply. You are suspended meanwhile; it costs nothing. | `question`, `timeout_s`, `to` |
| `reply` | any agent, once the run has more than one | Answer a question another agent asked you (its id is in the question). | `answer`, `id` |
| `list_agents` | any agent, once the run has more than one | The agents of this run: id, creator (`parent`), status, availability. | — |
| `wait_for` | any agent, once the run has more than one | Wait until the given agents are idle (all, or any one). You are suspended meanwhile. | `agents`, `all`, `timeout_s` |
| `set_availability` | any agent, once the run has more than one | open: messages may steer you. focused: steers become queued messages. closed: only your creator or the person reach you. | `availability` |
| `escalate` | sub-agents | Raise a question for the person. It goes to the main agent, which asks them. | `question` |
| `list_actions` | any agent, once an extension exposes an action or state | What the extensions in this harness let you do: each action with its description and arguments. | — |
| `call_action` | any agent, once an extension exposes an action or state | Run an extension's action, e.g. call_action(extension="theme", action="toggle"). See list_actions. | `action`, `args`, `extension` |
| `read_state` | any agent, once an extension exposes an action or state | Read a value an extension shares, e.g. read_state(extension="theme", key="current"). | `extension`, `key` |
| `claim` | any agent, once the run has more than one | Claim a file or area before you change it. Refused, naming who holds it, if another agent has it. | `resource` |
| `release` | any agent, once the run has more than one | Release a claim you hold. | `resource` |

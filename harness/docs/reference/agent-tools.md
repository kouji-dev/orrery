# Internal agent tools

Generated from `orrery-agents/src/tools.rs` by `AgentTools::reference_markdown`; a test fails when this file and the code disagree. Decision [0008](../decisions/0008-run-and-agents.md) §4.

Every agent gets these tools. A harness cannot replace or redefine them, but they pass the policy like any tool, and one that cannot apply is not offered: an agent alone in its run sees none of them.

Put `{{agent_tools}}` in a `systemPrompt` to include this list in the prompt.

An agent is in the run from the moment its spawn returns `started <id>`, its brief still being written in the background (decision [0034](../decisions/0034-briefs-never-block-a-spawn.md)): `list_agents` and `agent_inspect` show it busy `writing its brief`, `wait_for` waits for it as for any agent, and a message to it waits for its first run. A brief that comes back empty twice does not cost the agent: it starts from its task, and its outcome says `no brief: <why>`.

| Tool | Offered to | Does | Arguments |
| --- | --- | --- | --- |
| `agent_done` | sub-agents | Finish your task. `summary` is what your creator (the agent that started you) is told. End your turn after calling it. | `summary` |
| `agent_fail` | sub-agents | Give up on your task, saying why. Your creator is told. | `reason` |
| `report` | sub-agents | Send your creator a message; it reads it after its current step. | `message` |
| `send_message` | any agent, once the run has more than one | Send another agent in this run a message. mode: steer (its next step), queue (after its current task) or inject (context, no wake). | `message`, `mode`, `to` |
| `ask` | any agent, once the run has more than one | Ask another agent a question and wait for its reply. You are suspended meanwhile; it costs nothing. | `question`, `timeout_s`, `to` |
| `reply` | any agent, once the run has more than one | Answer a question another agent asked you (its id is in the question). | `answer`, `id` |
| `list_agents` | any agent, once the run has more than one | The agents of this run: id, creator (`parent`), status, availability. | — |
| `wait_for` | any agent, once the run has more than one | Usually not needed. Reports reach you on their own: each agent you spawn reports back when it is done, as your next turn or inside this one. Do not wait to gather results for the person: tell them what you started and carry on or end your turn. Wait only when your next step needs a result. Waits until the given agents finish (all, or any one); you are suspended meanwhile, and the person's messages wait too. Returns one outcome per agent: its report, its failure, a budget stop or cancellation with what it found so far, or — at a check-in (every 5 min by default) — where each still-working one is. Before spawning an agent again for the same task, read its outcome or agent_inspect it: a stopped agent's findings are in its outcome. | `agents`, `all`, `check_in_s`, `timeout_s` |
| `agent_inspect` | any agent, once the run has more than one | Look at an agent of this run without disturbing it: its state, the tool call it is on, its last steps, turns and cost so far, and its report if it has one. detail "thread" adds its whole thread. | `detail`, `id` |
| `set_availability` | any agent, once the run has more than one | open: messages may steer you. focused: steers become queued messages. closed: only your creator or the person reach you. | `availability` |
| `escalate` | sub-agents | Raise a question for the person. It goes to the main agent, which asks them. | `question` |
| `read_state` | any agent, once an extension shares state | Read a value an extension shares, e.g. read_state(extension="theme", key="current"). An extension's operations are tools of their own: call them directly. | `extension`, `key` |
| `claim` | any agent, once the run has more than one | Claim a file or area before you change it. Refused, naming who holds it, if another agent has it. | `resource` |
| `release` | any agent, once the run has more than one | Release a claim you hold. | `resource` |

## Task tools

Decision [0027](../decisions/0027-attached-and-background-tasks.md). Core's, registered under `tasks`, offered to every agent, and reached by a person through their commands. A process task's command is checked by the broker like any spawn; it belongs to the session, not to a run, and ends when stopped, when the session exits, or by itself. A continued session reports one that was running as `lost`, and never restarts it.

| Tool | Command | Does | Arguments |
| --- | --- | --- | --- |
| `tasks.start` | — | Start a command in the background, e.g. a dev server: it keeps running after this call and after the run, until stopped or the session ends. Its output goes to a log file. Returns the task's id. | `command`, `cwd`, `port` |
| `tasks.list` | `/tasks` | The session's tasks: background processes and agents, with id, state, age and port, and where to look: a process's log file (read it with builtin.read), an agent's thread (agent_inspect with its id). | — |
| `tasks.stop` | `/tasks stop` | Stop a task by id: a process is killed with everything it started, an agent is cancelled with its sub-agents. | `id` |

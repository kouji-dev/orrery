---
name: find-patterns
description: Find proven patterns, protocols and libraries that solve a defined problem. Use before designing any feature.
---
Someone has probably solved this problem already. Find out who, how, and what it cost them.

## 1. Define the problem
Write it without naming a solution:
- **Who** is stuck, doing **what**, and what happens today.
- **Kind of problem**, in general terms, such as "stream progress from a long job to several screens".
- **Limits**: speed, size, offline use, platforms, security, what must not break.
- **Done** means: one result you can observe.

If the text names a technology, rewrite it. "Add AG-UI" is a solution. "The screen cannot show what the agent is doing" is a problem.

## 2. Search, in this order
1. product/patterns.md and Orrery's own code. Reuse beats adding.
2. Open standards and protocols for this kind of problem.
3. How the best open source products solve it. Read their code and their issues, not only their README.
4. Mature Rust and TypeScript libraries.
5. Classic software patterns.

Search the web with the general words from step 1, then with the names you discover. Start one subagent per direction.
Prefer official specifications and source code to blog posts. Note the date, because this field moves fast.

Starting points. They are examples, so check their current state and look for newer ones:

| Problem | Look at |
|---|---|
| An agent needs tools or data | MCP |
| An editor or app needs to drive a coding agent | ACP, the Agent Client Protocol |
| A screen needs to show an agent's work live | AG-UI |
| Agents need to work with other agents | A2A |
| Several devices edit the same data | CRDTs, event sourcing |
| Long work must survive a crash | Durable execution, append-only logs |
| Others must extend the product | Plugin hosts, WebAssembly components |
| One part fails and drags down the rest | Timeouts, retries with backoff, circuit breakers |

Three protocols have used the name ACP. Make sure you are reading about the right one.

## 3. Judge each candidate
- Does it solve the whole problem, or only sound like it?
- Is it maintained? Who uses it in production?
- Does its license fit Orrery?
- Does it work with Rust, Tauri and Angular?
- What does it cost in size, speed, complexity and lock-in?
- How hard is it to remove later?

## 4. Report
Give two to four candidates. Always include "do it with what we have". For each: what it is, a link, the date you checked,
what fits, what does not, and one real product that uses it. Then recommend one and say what would change your mind.
Never claim a pattern is proven without a link.

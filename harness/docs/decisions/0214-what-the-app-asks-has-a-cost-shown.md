# 0214 · What the app asks has a cost shown

**Status.** proposed
**Date.** 2026-12-31
**Amends.** 0185 (no cost per session anywhere in the app): still so for sessions; what the app asks by itself is shown

## Context
With 0213 the app spends the person's plan while they do something else. They must see how much, and which part of the
app did it. The Cost view removed by 0185 guessed the numbers of the person's own sessions and stayed empty.

## Decision
1. **Every question that started a program is one line** in `usage/ask.jsonl`, in the Orrery home: when, who asked,
   what for, the agent, the model that ran, the effort, how long, the tokens, the price, how it ended. Never its text,
   nor the name of a session or a folder.
2. **The service writes it,** also when the question failed or timed out: it was paid for too.
3. **The numbers are the CLI's own.** Tokens it did not report are counted from the text's length and marked `≈`. A
   price is shown only when the CLI gives one: Orrery keeps no price list.
4. **A price is called an estimate,** and the tile says whether a plan, a key or another service pays.
5. **Settings › Cost shows it:** a range, five totals, a chart split by who asked or by model, and the questions, 50 a
   page.
6. **The record is bounded.** Past 4 MB its oldest whole days are folded into totals by day (`ask-days.jsonl`), which
   are kept 400 days.
7. **The person's sessions are not counted,** nor an agent an extension starts by itself. The page says so.

## Consequences
- A folded day has its totals and its chart, and no list of questions.
- To clear the record, the person deletes the two files. There is no button.
- A record over 32 MB is not read; the page says so.
- No limit on spending and no export. The service pauses after 3 failures, not after an amount.
- With a plan the price is what the same tokens would cost with a key: nothing is billed.
- Another window's questions show at the next reading.

## Open questions
A limit for each day. Prices for agents that report none. A cost for sessions, if a CLI ever gives a real one.

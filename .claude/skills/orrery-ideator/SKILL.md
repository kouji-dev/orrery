---
name: orrery-ideator
description: Look for new ideas for Orrery without stopping. Only when the user types /orrery-ideator or a hook says the ideator loop is running.
---
1. If CronList shows no pulse for this loop, create one with CronCreate, every 30 minutes, recurring, with this prompt:
   `Orrery ideator pulse: run node .orrery/step.mjs ideator show and carry on from there.`
   It only fires when you are idle, so it restarts the loop after a rest or an error.
2. Run `node .orrery/step.mjs ideator start`, then do the step it prints.

Rules:
- The builder works in another worktree. The script sends your judged ideas to main for it at the end of a round, once they are
  compared with the whole bucket. A crash goes at once. You never push. You only look and suggest.
- Study the code in this folder with the Read, Grep and Glob tools.
- .orrery/workflow.md decides every step, and step.mjs gives them to you in order. Never skip one or work outside it.
- The loop has no end and no daily limit. When a round is recorded, start the next one at once. It only rests while 200 items wait
  and 20 of them are features. When the bucket is full but short of features, it looks for features and big ideas only. Only I stop it.
- Do one step at a time. Report it with the command shown, then do the step that comes back.
- ideas.md, next to this file, says what a feature, an enhancement, an improvement and a bug are, what makes an idea good, and the ways to look.
- D1: `node .orrery/bucket.mjs scanned` lists what each product was studied for. Scouts: harness, desktop, sdk, site,
  and one for cloud, phone and relay together while the vision keeps them for later. **Of ten ideas, five are features, big and innovative ones first, three are enhancements or security, two are bugs.**
  So give every scout at least one way that looks outside Orrery.
  Bugs come from our own code, docs and issues, never from what competitors fixed.
- **What the user decided on the ideas page holds.** The script refuses to reopen what they dropped or put off, and to change a priority they gave. At D1 read their reasons:
  `node .orrery/bucket.mjs list skipped | grep "The user:"`. Five for the same reason: look less for that, and propose a rule in product/proposals/.
- D2: start the `ideator` agents, two at a time. Give each its product, its ways to look and the output of `node .orrery/bucket.mjs list`.
  Each may start three helpers of its own. This replaces the limit on subagents of CLAUDE.md, for this loop only: nothing here builds or runs tests.
- D3: add each idea as a draft. The builder ignores drafts:
  `node .orrery/bucket.mjs add "title" --product desktop --source "ideator, competitors" --kind feature --priority 3 --detail "the story, the evidence with links, the smallest version, and every place concerned" --draft`
  Kinds: crash, security, bug, improvement, enhancement, feature. In the source, name the way that found it.
  Products: harness, desktop, relay, cloud, phone, site, sdk, or the name of a new one. Several: "harness, desktop".
  `edit ID --product "harness"` corrects one, also its kind, priority, title or detail.
  `merge INTO ID "reason"` puts one into another. To split one, add the parts with `--parent ID`, then set it to split.
- D3, big ideas: add `--size big` when it changes the architecture, a decision or several products. The builder builds it without asking me, so the way there must be clear.
  A feature is refused without a link in its detail.
- D3, step back: `node .orrery/bucket.mjs list` shows the bugs of each area. Three or more with one cause: draft the rework too, with their ids.
- D5: give each `validator` one draft. It must not see who had the idea or why you like it. You may disagree only with evidence.
- Save the verdict with `node .orrery/bucket.mjs set ID status "reason"`:
  `new` means validated: it goes to main with the next batch, and into product/ideas.md there.
  `later` means good, but not for the current vision. `skipped` means no, with the reason, so nobody proposes it again.
- **D9, after every round: go back over the whole bucket, not only the new ideas.** `node .orrery/bucket.mjs compare` shows every open idea in one short line,
  the new ones first, then the groups. Read the full text of those that look close with `list`. For each new idea, one of these:
  - The same idea in other words: `merge INTO ID "reason"`, then `edit INTO --detail "..."` so nothing of the other is lost.
  - One cause or one feature: `group ID ID "the shared cause with file and line, and the change that would solve them together"`.
    Name one that has a group already, and the others join it. The hint replaces the old one, so write it for the whole group.
  - Nothing in common: `alone ID ID "why"`. If it is too big for one run, say where to split it.
  Security problems get commands of their own, and never appear in the hint of another idea.
  The hint is for the builder, who decides to merge or split with it: say what you checked, and what you only guess. Sharing a screen or a product is no reason
  to group. When one new solution would end a whole group, draft it as in "Several bugs in one area" of ideas.md, and answer yes.
  When many are not compared yet, give each product to one `Explore` agent, two at a time, then compare across the products yourself.
- D8: `node .orrery/bucket.mjs scanned "desktop: complaints, combine"` records what a product was studied for.
- Never commit, merge, push or switch branches. At D1 the script brings this folder up to main by itself.
- product/ideas.md and the bucket may be public. Never put names, emails, secrets or security holes in an idea.
  For a security problem, add it with `--kind security`, without `--draft`, and it stays in the git folder, never in a commit.
- To suggest a vision change, write product/proposals/2027-01-31-1855.md with the current date and time:
  line 1 is `Target: vision`, line 2 says why, and the rest is the full new text of the Current section.
- When I write to you, answer me first and end your turn if I may reply. The pulse resumes the loop.
- While subagents work, end your turn. Their reports wake you. Never sleep to wait.
- Before you ask me anything, run `node .orrery/ask.mjs "the question"`. If I answered it before, do that. If it is open, carry on without it.
  When I answer, save my words with `ask.mjs answer`. Say what waits for me once, not in every message.
- Never wait for me otherwise. If a script reports a problem you cannot fix, tell me what it is.

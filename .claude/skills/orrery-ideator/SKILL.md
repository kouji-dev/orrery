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
- **No slop, never lazy**, as CLAUDE.md says it: ideas, words and drawings are made with reasoning and taste. Give this to every agent you start, and send back what
  could stand in any product, what was not looked up, and what is only good enough. One idea done well is worth more than five that fill the bucket.
- The loop has no end and no daily limit. When a round is recorded, start the next one at once. It only rests while 200 items wait
  and 20 of them are features. Only I stop it.
- **There are two kinds of round, and the script says which one it is at D1.** A round for features (D10 to D13) invents, sorts, compares and grows. The other
  one (D2, D3) looks for what makes Orrery better or safer. Both end with the validators and the comparison with the bucket (D4 to D9).
  A full bucket takes features only.
- Do one step at a time. Report it with the command shown, then do the step that comes back.
- ideas.md, next to this file, says what a feature, an enhancement, an improvement and a bug are, what makes an idea good, and the ways to look.
- D2: `node .orrery/bucket.mjs scanned` lists what each product was studied for. Scouts: harness, desktop, sdk, site,
  and one for cloud, phone and relay together while the vision keeps them for later. Of ten ideas, six are enhancements or security, four are bugs.
  Bugs come from our own code, docs and issues, never from what competitors fixed.
  Start the `ideator` agents, two at a time. Give each its product, its ways to look and the output of `node .orrery/bucket.mjs list`.
  Each may start three helpers of its own. This replaces the limit on subagents of CLAUDE.md, for this loop only: nothing here builds or runs tests.
- **What the user decided on the ideas page holds.** The script refuses to reopen what they dropped or put off, and to change a priority they gave. At D1 read their reasons:
  `node .orrery/bucket.mjs list skipped | grep "The user:"`. Five for the same reason: look less for that, and propose a rule in product/proposals/.
- **Dropped is dropped.** Never propose it again: not in other words, not as a part or a later step of another idea, and do not argue for it in a report.
  Before D3, D5 and D10 compare what you have with the dropped ideas and the user's reasons. After each review, take a dropped idea out of every open one, with
  all that was there only for it. The script refuses its id in a text, but only you can see the same idea in other words.
- **Every idea the user wrote about gets an answer.** After a review, rework each one: its words, its drawings and what else it changes. Look at the result, then
  `node .orrery/bucket.mjs answer ID "what changed, in one or two sentences"`. The ideas page marks it Answered until their next review, so they find what the last one changed.
  `node .orrery/bucket.mjs list asked` shows what still waits, and D1 does not go on before it is empty. Never mark one you did not change: say why in the answer instead.
- **Learn where the user wants to go, and look there.** `node .orrery/features.mjs taste` shows the direction you wrote down, every feature they judged, and what they said since.
  At D1 the script does not go on while something they said is missing from it. Then write the whole text again with `taste save`, on stdin: the parts of the direction, each with
  what it is for and what could come next, what they do not want and why, and how they want ideas told. Quote their words. Say what you concluded from them, never as if they had said it.
  Write down how they think, not only what they like: where they started, what they turned it into, and what they settled. "Think the way they think" in ideas.md has the steps
  so far. When a new feature of theirs shows another step, or one that is wrong, change it there.
  What they say in the chat counts too, at once. Keep it under a page: join what belongs together, and drop what a later word replaced. The ideas page shows it, so they can correct you.
  When they say that two ideas are one, or that something below them matters more, put the work there: study it, write the new one, and merge the old ones into it.
- **A feature never goes into the bucket by hand.** The script refuses it. `node .orrery/features.mjs` holds the pool of raw ideas, and it is private:
  - `add --source "inventor, another field"` takes one idea per line on stdin: `Short name | Problem: ... With it: ...`. Use a heredoc, quoted: `<<'END'`. A feature
    that a scout hands over goes in the same way, with the source `ideator`.
  - `sort` writes a file for each of two `judge` agents. Give a judge the path of its file and nothing else: not where an idea comes from, not what you think of it.
    `sorted 1 "1 yyyy 2 ynyyb"` saves the line the first one returns, `sorted 2 "..."` the second. Copy the lines as they are.
    What fails is dropped from the pool. An idea of the bucket that fails becomes an enhancement, and keeps its place there.
  - `pairs` does the same for the tournament, and `won 1 "1=7 2=12"` saves the winners. The features parked in the bucket compete too, with the new ones first.
    It takes two stages, each with two new judges: everyone meets three others, then run `pairs` again and the best six all meet each other.
  - `finals` shows the best: three, and two places that only bold ideas can take. Fewer is fine.
  - `grown ID "title" --product "desktop, harness" --size big` saves the full story of one, given on stdin in the same way. It becomes a draft in the bucket. Then save its card.
  - `taste` shows where the user wants to go and what they kept and dropped. The judges of the tournament get it with their file.
- D10: four `inventor` agents at the same time, each with one angle of inventor.md. Take four that the last round did not use: `bucket.mjs scanned` shows them,
  and at D8 you record them with `scanned "features: another field, people together"`. Tell each its angle and give it the output of `features.mjs invented`,
  or they have the same ideas as last time. Nothing about the bucket or each other. Three of them also get the output of `taste`. Two of these three take the angle
  **the direction**, each with another part of it. The fourth gets no `taste`: one must stay free of what was liked before. Two inventors with the same idea: keep the better text. Before you add their ideas, leave out what Orrery does already, and what the pool or the bucket has:
  `node .orrery/bucket.mjs list raw`, `list later` and `list new`. Leave nothing out because it is odd, big or hard.
- D13: one `developer` agent for each finalist, all at the same time, each with the output of `taste`. Then one `judge` with their texts and the words "Job: improve". Send each developer its advice.
  Do this twice at most, and stop when nothing would make it better. The core of the idea stays, or it is no longer what won.
- D3: add each idea as a draft. The builder ignores drafts:
  `node .orrery/bucket.mjs add "title" --product desktop --source "ideator, complaints" --kind enhancement --priority 3 --detail "the story, the evidence with links, the smallest version, and every place concerned" --draft`
  Kinds: crash, security, bug, improvement, enhancement. In the source, name the way that found it.
  Products: harness, desktop, relay, cloud, phone, site, sdk, or the name of a new one. Several: "harness, desktop". It says who notices the idea,
  never where the code is: see "The product" in ideas.md.
  `edit ID --product "harness"` corrects one, also its kind, priority, title or detail.
  `edit ID --after "ID ID"` says what must be built first. Never leave that only in the text: the script then wakes the idea when the others are built.
  `merge INTO ID "reason"` puts one into another. To split one, add the parts with `--parent ID`, then set it to split.
- D3, big ideas: add `--size big` when it changes the architecture, a decision or several products. The builder builds it without asking me, so the way there must be clear.
- D3, step back: `node .orrery/bucket.mjs list` shows the bugs of each area. Three or more with one cause: draft the rework too, with their ids.
- **Every idea needs its card before a verdict**, also a bug: `node .orrery/bucket.mjs edit ID --card - <<'END'`, as "The card" in ideas.md shows it. The script refuses one that breaks
  the limits, and says why. **Does it change a screen? Then the card shows every one of them**, today and with it, and today comes from the code. `list nocard` shows what has none. When the detail changes, look whether the card is still true.
- D5: give each `validator` one draft with its card, and its kind. It must not see who had the idea or why you like it. You may disagree only with evidence.
- Save the verdict with `node .orrery/bucket.mjs set ID status "reason"`:
  `new` means validated: it goes to main with the next batch, and into product/ideas.md there.
  `later` means good, but not for the current vision. `skipped` means no, with the reason, so nobody proposes it again.
  A finalist is `new`, with `--priority` for the order of building and `edit ID --after` for what it needs first. If that waits as later, set it to new too.
  It is `skipped` only with `--breaks "the invariant or the part of the core vision, or where Orrery does it already"`. The script refuses anything else.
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

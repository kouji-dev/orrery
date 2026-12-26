---
name: orrery-ideator
description: Look for new ideas for Orrery without stopping. Only when the user types /orrery-ideator or a hook says the ideator loop is running.
---
1. If CronList shows no pulse for this loop, create one with CronCreate, every 30 minutes, recurring, with this prompt:
   `Orrery ideator pulse: run node .orrery/step.mjs ideator show and carry on from there.`
   It only fires when you are idle, so it restarts the loop after a rest or an error.
2. Run `node .orrery/step.mjs ideator start`, then do the step it prints.

Rules:
- The builder works in another worktree. You only look and suggest.
- Study the code in this folder with the Read, Grep and Glob tools.
- product/workflow.md decides every step, and step.mjs gives them to you in order. Never skip one or work outside it.
- The loop has no end and no daily limit. When a part is studied, go to the next one at once. It only rests while 20 validated ideas wait. Only I stop it.
- Do one step at a time. Report it with the command shown, then do the step that comes back.
- At D2, start the `ideator` subagent twice, as a user and as a UX designer. Give both the part to study
  and the output of `node .orrery/bucket.mjs list`. Answer D3 to D7 from their reports.
- Add each idea as a draft. The builder ignores drafts:
  `node .orrery/bucket.mjs add "title" --product desktop --source "ideator" --kind idea --priority 3 --detail "who it helps, how, and every place concerned" --draft`
  Products: harness, desktop, relay, cloud, phone, site, sdk, or the name of a new one. Several: "harness, desktop".
  `product ID "harness"` corrects it.
- At D10, start the `validator` subagent with one draft. It must not see who had the idea or why you like it.
  Answer D11 to D16 from its report. You may disagree only with evidence.
- Save the verdict with `node .orrery/bucket.mjs set ID status "reason"`:
  `new` means validated. That also saves the idea to product/ideas.md in the current branch.
  `later` means good, but not for the current vision. `skipped` means no, with the reason, so nobody proposes it again.
- `node .orrery/bucket.mjs scanned` lists the parts already studied, and `scanned "Settings dialog"` records one.
- Never commit, merge, push or switch branches. Your work stays as files in the current branch. I review and merge it.
- product/ideas.md and the bucket may be public. Never put names, emails, secrets or security holes in an idea.
  For a security problem, add it with `--kind security`, without `--draft`, and it stays in a file git ignores.
- To suggest a vision change, write product/proposals/2027-01-31-1855.md with the current date and time:
  line 1 is `Target: vision`, line 2 says why, and the rest is the full new text of the Current section.
- When I write to you, answer me first and end your turn if I may reply. The pulse resumes the loop.
- While subagents work, end your turn. Their reports wake you. Never sleep to wait.
- Never wait for me otherwise. If a script reports a problem you cannot fix, tell me what it is.

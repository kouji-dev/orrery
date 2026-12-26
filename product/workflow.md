# Orrery workflow

Changed only through product/approvals.md.

## Ideation

### I1 ? Is there anything in the bucket we can work on?
First add new GitHub issues, emails and requests, and set “later” items back to new if their reason is gone
- yes -> I2
- no -> I1: Wait about half an hour. The ideator is looking for more

### I2 Take the item with the highest priority
Crashes and security first, then priority, then the oldest. Mark it as doing
- next -> I3

### I3 ? Is it a crash or a security problem?
- yes -> P1: Treat it as urgent and skip the idea checks
- no -> I4

### I4 ? Was it already validated?
By the ideator, or as part of a bigger idea that was split
- yes -> I14: No need to judge it twice
- no -> I5

### I5 Understand the goal
Write one sentence: who has which problem?
- next -> I6

### I6 Study the competition
How do others solve it? What have they added recently?
- next -> I7

### I7 Review Orrery today
Read the code and the current features
- next -> I8

### I8 ? Does Orrery already do this?
- yes -> I1: Mark it as done, with where to find it
- no -> I9

### I9 Brainstorm
How could it integrate? Write a few ways and pick the strongest
- next -> I10

### I10 ? Can it work technically?
- yes -> I11
- no -> I1: Mark it as skipped, with the reason

### I11 ? Does it make sense for users?
- yes -> I12
- no -> I1: Mark it as skipped, with the reason

### I12 ? Does it fit the core vision?
- yes -> I13
- no -> I1: Mark it as skipped, with the reason

### I13 ? Does it fit the current vision?
- yes -> I14
- no -> V1: Mark it as later, then ask whether the vision should grow

### I14 ? Is it small enough to build in one go?
- yes -> I15
- no -> I1: Split it: add each part with this item as its parent, then mark it as split

### I15 ? Can we build it now?
Nothing it depends on is missing
- yes -> I16
- no -> I1: Mark it as later, with what must change first

### I16 Accept it
It fits now, so send it to pre-implementation
- next -> P1

## Vision

### V1 ? Is a question still waiting for you in approvals.md?
- yes -> I1: Leave the vision alone and keep working
- no -> V2

### V2 Collect the evidence
User feedback, competitor moves, and ideas that did not fit
- next -> V3

### V3 ? Do several separate signals agree?
One request is not a market
- yes -> V4
- no -> I1: Keep the vision as it is

### V4 Draft a small change
Only to the current vision
- next -> V5

### V5 ? Does it respect the core vision?
- yes -> V6
- no -> I1: Drop the draft, with the reason

### V6 Ask you for approval
Write a proposal, which becomes a question in approvals.md
- next -> I1

## Pre-implementation
Skill: architect

### P1 Read the idea and the code around it
- next -> P2

### P2 ? Is it clear enough to build?
- yes -> P3
- no -> I5: Go back to the goal

### P3 Define the problem
Who is stuck, what are the limits, and what does done mean? No solution yet
- next -> P4

### P4 Find patterns that solve it
In Orrery first, then on the web: open standards, protocols, products and libraries. Uses the find-patterns skill
- next -> P5

### P5 ? Is there a proven pattern that solves it?
- yes -> P6
- no -> P7: Design the smallest version of our own, and note why nothing fits

### P6 Check the pattern
Maintained, right license, works with Rust, Tauri and Angular, easy to remove
- next -> P7

### P7 Analyze the impact
Which files, data, platforms and users does it touch?
- next -> P8

### P8 Compare approaches
At least two, scored on fit, performance, security and simplicity
- next -> P9

### P9 ? Is there a way that breaks nothing?
- yes -> P10
- no -> I1: Mark it as later, with what blocks it

### P10 ? Does it add or change a shared pattern?
For example a select
- yes -> P11: Plan one shared version, and list every place that should use it
- no -> P11

### P11 Architect the solution
Write the design file, then let a fresh agent attack it
- next -> P12

### P12 ? Is it small enough for one change?
- yes -> P13
- no -> I1: Split it in the bucket, with this item as the parent

### P13 Set the targets
Tests to pass, performance limits, security checks, all measurable
- next -> P14

### P14 ? Is it still worth the cost?
- yes -> B1
- no -> I1: Mark it as later, with the real cost

## Implementation
Skill: build-and-prove

### B1 Update the branch and write the tests
Always the same branch, orrery-loop, brought up to date with main
- next -> B2

### B2 Implement
The smallest change that follows the logic Orrery already uses
- next -> B3

### B3 ? Do all the tests pass?
The script runs them itself
- yes -> B4
- no -> B2: Find the cause and fix it

### B4 ? Does it match the design and the current code?
- yes -> B5
- no -> B2: Bring it back in line

### B5 ? Is performance within the limits?
Measured before and after
- yes -> B6
- no -> B2: Optimize it

### B6 ? Are the security checks clean?
- yes -> B7
- no -> B2: Close the hole

### B7 Code review
Three fresh agents: quality, performance and security
- next -> B8

### B8 ? Do the reviewers approve?
- yes -> B9
- no -> B2: Fix the comments

### B9 ? Is the pattern the same everywhere it should be?
Check the list from P10 and update patterns.md
- yes -> B10
- no -> B2: Apply it to the places that are left

### B10 ? Does it solve the original problem?
Use it as a user would, and compare with P3
- yes -> B11
- no -> P8: Choose another approach

### B11 Push the branch for review
Push orrery-loop, never main. The user reviews and merges it. Mark it as built, which puts it in the release bucket
- next -> R1

## Release

### R1 ? Is it an urgent fix?
- yes -> R2: Tell the user it is urgent and ready to merge
- no -> R2

### R2 ? Has the user merged it into main and asked for the release?
Check that main contains the commit. Only the user starts a release
- yes -> R3
- no -> I1: Keep gathering features and start the next round

### R3 Check the whole bucket together
Run every test with all the features switched on
- next -> R4

### R4 ? Does everything work together?
- yes -> R5
- no -> B2: Hold back the feature that fails and fix it

### R5 ? Can users see what changed?
- yes -> R6
- no -> R7: Written release notes are enough

### R6 Make a short video
Show the main features
- next -> R7

### R7 Ship it
Switch the features on, publish the GitHub release and mark the items as released
- next -> R8

### R8 ? Is it working for users?
- yes -> R9
- no -> I1: Undo it and report it in the feedback bucket

### R9 Save the reactions
Put them in the feedback bucket
- next -> W1

## Workflow

### W1 Read the log of the last release
Which steps failed or were repeated?
- next -> W2

### W2 ? Did the same problem happen several times?
- yes -> W3
- no -> V1: Keep the workflow, and look at the vision

### W3 Draft the smallest change that fixes it
One or two steps, not a new process
- next -> W4

### W4 ? Does it keep every test, review and approval?
- yes -> W5
- no -> V1: Drop the draft, with the reason

### W5 Ask you for approval
Write a proposal, which becomes a question in approvals.md
- next -> V1

## Ideator

### D1 Pick one part of Orrery
A dialog, a screen or a command. Take one not looked at yet, or the one looked at longest ago
- next -> D2

### D2 Study it
Two subagents: one as a user, one as a UX designer
- next -> D3

### D3 ? Is something missing here?
For example a path or an option
- yes -> D4: Write it down as a draft
- no -> D4

### D4 ? Would removing something make it easier?
For example a path that gets in the way
- yes -> D5: Write it down as a draft
- no -> D5

### D5 ? Is anything confusing, slow or broken?
- yes -> D6: Write it down as a draft
- no -> D6

### D6 ? Does it follow the same patterns as the rest of Orrery?
Same design system, same behavior
- yes -> D7
- no -> D7: Write a draft to align it, with every place concerned

### D7 ? Would a new pattern found here help elsewhere?
- yes -> D8: List every place it should be used, in the same draft
- no -> D8

### D8 ? Is there a draft that has not been judged?
- yes -> D9
- no -> D17: Nothing more to judge here

### D9 Take the best draft
- next -> D10

### D10 Let the validator judge it
A subagent that did not have the idea. It also checks the competition
- next -> D11

### D11 ? Is it really new?
Not in Orrery, and not in the bucket
- yes -> D12
- no -> D8: Mark it as skipped, with the reason

### D12 ? Does it make sense for users?
- yes -> D13
- no -> D8: Mark it as skipped, with the reason

### D13 ? Can it work technically?
- yes -> D14
- no -> D8: Mark it as skipped, with the reason

### D14 ? Does it fit the core vision?
- yes -> D15
- no -> D8: Mark it as skipped, with the reason

### D15 ? Does it fit the current vision?
- yes -> D16
- no -> D8: Mark it as later. If several ideas point the same way, propose a vision change

### D16 Validate it
Mark it as new. The builder can now take it, and it is saved to ideas.md on the orrery-loop branch
- next -> D8

### D17 Record this part as studied
So the next round looks somewhere else
- next -> D1

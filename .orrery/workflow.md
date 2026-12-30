# Orrery workflow

Changed only through product/approvals.md.

## Ideation

### I1 ? Is there anything in the bucket we can work on?
First add new GitHub issues, emails and requests, and set “later” items back to new if their reason is gone.
Then `node .orrery/ask.mjs repeats`: what was refused five times needs a rule, or another way of working. Propose it, or change the way you work
- yes -> I2
- no -> I1: Wait about half an hour. The ideator is looking for more

### I2 Pick a run
One to five items that share a subject or the same code. Of ten runs, five are for new features, three for security and enhancements, two for bugs and fixes: `next` says whose turn it is, and the first item is one of those. It also says which “later” items can start now, because what they waited for is built. Only a crash goes before its turn. A crash or a security problem runs alone. Look at its group and the hints first: merge what one change solves, take what belongs together into the same run, and split what is too big. A hint is advice: check it in the code. Then start the run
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

### I14 ? Is every item small enough to build in one go?
- yes -> I15
- no -> I15: Split the big ones: add each part with the item as its parent, in an order that leaves Orrery working after each part, and mark the item as split, which takes it out of the run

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
At least two, scored on fit, performance, security and simplicity. For several bugs in one area, one of them is to rework the area
- next -> P9

### P9 ? Is there a way that breaks nothing?
A big idea may change the architecture and the decisions it names, never more, and never an invariant. The run adds the new decision with the status proposed, and leaves the old one as it is until the user accepts. Its design holds the way over for what exists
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
- yes -> P13: Divide it into at most three parts that share no file and can be built at the same time
- no -> I1: Split it in the bucket, with this item as the parent

### P13 Set the targets
Tests to pass, performance limits, security checks, all measurable
- next -> P14

### P14 ? Is it still worth the cost?
- yes -> B1
- no -> I1: Mark it as later, with the real cost

## Implementation
Skill: build-and-prove

### B1 Write the tests
For each item its own tests, so each can be proven alone. In the current branch. Commit only at B11. Never merge, push or switch branches
- next -> B2

### B2 Implement
One subagent per part, at most three at the same time, each with its own files. The smallest change that follows the logic Orrery already uses
- next -> B3

### B3 ? Does every item pass its own tests?
One item after the other, never two test runs at once. The script runs its own check too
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

### B10 ? Does it solve the original problems?
Use each item as a user would, and compare with P3
- yes -> B12
- no -> P8: Choose another approach

### B11 Leave the work for review
Write the files of each item in the design file. Commit the run on this branch with `node .orrery/step.mjs builder commit "what changed"`, and push nothing. It also marks each item as built, which puts it in the release bucket. The user reviews and merges it later, and the loop does not wait for that. For a big idea, start the design file with what to look at first and how to take it out again
- next -> R1

### B12 ? Does everything work together?
The merger, a fresh agent, reads all the changes as one and runs the whole test suites
- yes -> B11
- no -> B2: Fix what breaks between the items, or take the item that breaks the others out of the run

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
Switch the features on and give the user the release command: the loops cannot push or publish. When it is out, mark the items as released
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

### D1 ? Is this a round for features?
The script says it above: the two kinds of round take turns, and a full bucket takes features only
- yes -> D10
- no -> D2

### D10 Invent
Four inventors at the same time, each from an angle of its own. They see neither the bucket, nor the code, nor each other's ideas, and nobody judges yet. Leave out what Orrery does already and what is in the pool or the bucket, and put the rest in the pool
- next -> D11

### D11 Sort
Two judges put every idea through the four tests of a feature, without knowing where it comes from. Both must say yes to all four. What fails is no feature, however good it is
- next -> D12

### D12 Let them compete
The features meet in pairs, the parked ones of the bucket too, and bold ones only meet bold ones. Two judges choose which gives people more
- next -> D13

### D13 Grow the finalists
The best three, and two places that only bold ideas can take. A developer makes each one stronger, then finds the way there. A judge says what would make people want it more, and the developer uses it, twice at most. Save each as a draft
- next -> D4

### D2 Send one scout per product
Each with one or two ways to look that were not used last time. Two scouts at a time, each with at most three helpers. Of ten ideas, six make something better or safer, four are bugs. A feature that comes up goes to the pool. What they say about the outside comes from pages they opened now, never from memory
- next -> D3

### D3 Write the drafts
Merge the ones that say the same, also across products. Drop the ones without a story or evidence. Then step back: when three or more bugs sit in one area, also draft the rework that would end them all
- next -> D4

### D4 ? Is there a draft that has not been judged?
- yes -> D5
- no -> D9

### D5 Let the validators judge
Up to three at the same time, one draft each. They did not have the idea. A feature has won already, so they only check that Orrery can build it, and what comes first. The others they judge as the person who would use it
- next -> D6

### D6 Save each verdict
A finalist is new, with a priority for the order of building and what it needs first. Only an invariant, the core vision or a feature Orrery has already stops it.
The others need five times yes: it is new, people would use it, it can work, it fits the core vision and the current vision. Later if only the current vision says no. Skipped otherwise, with the reason
- next -> D4

### D9 ? Would one new solution end a whole group of ideas?
First compare every new idea with the whole bucket, old ideas too: `node .orrery/bucket.mjs compare`. The script does not go on while one is left.
Merge what is the same idea. Group what one change would solve, or what belongs to the same feature, with the shared cause as the hint. Mark the rest as alone, with a hint when it should be split
- yes -> D5: Draft that solution, with the ids of the ideas it ends, and let it be judged
- no -> D7

### D7 ? Do several later ideas point the same way?
- yes -> D8: Propose a change to the current vision
- no -> D8

### D8 Record the round
Each product with the ways used, so the next round looks another way. The script then sends the judged ideas to main
- next -> D1

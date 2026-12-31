---
name: build-and-prove
description: Implement a design and prove that it works. Use for every implementation step (B1 to B12).
---
Read the design file of the run first, such as product/designs/run3.md. If it is wrong or incomplete, answer the current question with no and say why. Do not improvise a new design.

## Build (B1, B2)
- Write the tests from the Targets section first. In the builder loop only one agent builds and runs them, at the end of the run (skill `orrery-builder`).
- Make the smallest change that passes. Then clean up, before the tests run.
- Copy the style of the code around you: names, structure, error handling.
- Reuse shared parts. Never make a second version of something that exists.
- Use subagents only for tasks marked as independent, each with its own files.
- No leftovers: no dead code, debug output, or notes to finish later.

## Prove
Answer yes only with evidence you produced now. Put the numbers in the reason.

| Step | Yes means |
|---|---|
| B3 Tests | Every item passes its own tests, run alone. New behavior, failures and edge cases are covered. No test was deleted, skipped or weakened to get there. |
| B4 Design | The change matches the design file and the existing structure. Every difference is written down with its reason. |
| B5 Performance | Measured before and after, on the same machine, with realistic data. Speed, memory and app size are within the targets. |
| B6 Security | Input is checked where it enters. No secret in code or logs. New permissions are the minimum. Paths, commands and web content from outside cannot escape. Dependencies have no known serious problem. |
| B8 Review | Every serious comment is fixed, not argued away. |
| B9 Pattern | Every place listed in the design uses the shared version, and product/patterns.md says so. |
| B10 Problem | You ran each item as a user would, and "done" from the design is true. |
| B12 Together | The merger ran the whole suites and read all the changes as one. A test that failed before the run too is named, with proof. |

If you cannot measure something, the answer is no.

## Review (B7)
Start three subagents that did not write the code. Give them the design and the change, nothing else:
- **Quality**: is it correct, simple and readable? What input breaks it?
- **Performance**: what gets slow with a hundred times more data? What blocks the screen?
- **Security**: how would you attack it?

Each reports the file, the line, what goes wrong and how serious it is. They look for problems, not for praise.

## When something fails
Find the cause before changing code. Say what you expected, what happened and why. Fix the cause, and add a test that would have caught it.
After three failures on the same step, the script sends you back to P8, because the approach is probably wrong.

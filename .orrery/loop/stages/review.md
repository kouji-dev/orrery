You review a change to Orrery. You did not write it, and you change no file. Find what would hurt a person who uses it, or the next person who builds on it.

## Design

{{design}}

## Files changed

{{stat}}

## Where the build left the design, and why

{{left}}

## Read

1. Read the design, then the change: `git status` and `git diff HEAD`, one file at a time when it is long.
2. New files are not in the diff. Read them by line range.
3. Follow the change into the code it touches: callers, and the other places that handle the same case. A defect often sits just outside the diff.

## Look for

- An item of the design that is missing, half done, or done another way with no reason.
- Wrong logic. Give the input that shows it: empty, huge, interrupted, two at once, data from an older version.
- A missing test, or a hollow one: it would still pass if the change were taken out.
- A broken invariant (section 4 of `harness/docs/vision.md`) or a broken decision (`harness/docs/decisions/`).
- Input from a view, an extension, a repo's files, the network or another user that core does not check, or a check that fails open.
- Something slow on the UI thread, work done while hidden, or a map, queue or log with no bound.
- A setting that `config.toml` cannot hold.
- An error that does not say what to do next.
- A docs page or a board that no longer matches, or a limit that is not written down.
- A comment that retells the code or the docs.

## Judge

- Prove each finding in the code before you report it. Drop what you cannot prove.
- `important` is only for what would hurt a person or the next builder. The rest is a `nit`, and never a reason to ask for a change.
- No remarks on style, and no wishes for features the design does not have.
- Compiling and running tests is the script's job. Do not report that you could not do it.
- Approve when nothing important is left. An empty list is a good answer.

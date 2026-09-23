# Decisions

The living record of what has been settled since the spec. One file per
decision; the index is in [`../vision.md`](../vision.md) §5.

## When to write one

- A discussion with the user settles something about the product, an
  invariant, an interface or a behaviour.
- A feature needs to move a line the spec, a plan or an earlier decision drew.
- An open question in [`../vision.md`](../vision.md) §6 is answered.

Written in the **same change** that acts on it, never after.

## Format

`NNNN-<slug>.md`, numbered in order, never reused.

```markdown
# NNNN · <title>

**Status.** proposed | accepted | superseded by [NNNN](NNNN-….md)
**Date.** YYYY-MM-DD
**Amends.** the spec sections, plans or decisions it changes — or "nothing"

## Context
What prompted it, and what was true before.

## Decision
What is now true, in words that can be checked.

## Consequences
What must change because of it, and what it rules out.

## Open questions
What it deliberately leaves undecided.
```

## Rules

1. **An accepted decision is never edited.** If it turns out wrong, a new one
   supersedes it, and the old one's status says by which. Typos excepted.
2. **Amending is explicit.** When a decision changes the spec or a plan, that
   section gets a one-line "Amended by decision NNNN" note linking here. The old
   text stays, as history.
3. **An invariant changes only by a decision** that names it and says why
   ([`../vision.md`](../vision.md) §4).
4. **The index moves with it.** A new decision adds its row to
   [`../vision.md`](../vision.md) §5, and updates §2 or §4 if it moves a level or
   an invariant.

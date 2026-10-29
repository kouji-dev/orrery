# Platform decisions

One file per settled question about the platform. The index is in [`../vision.md`](../vision.md) §5.
The format and the rules are the harness's, from [`harness/docs/decisions/README.md`](../../harness/docs/decisions/README.md):

- `NNNN-<slug>.md`, numbered in order, never reused. These are numbered on their own, apart from the harness's.
- Written in the same change that acts on it.
- An accepted decision is never edited. A newer one supersedes it.
- A new decision adds its row to `vision.md` §5, and updates §2–§4 when it moves a part, a principle or an invariant.

```markdown
# NNNN · <title>

**Status.** proposed | accepted | superseded by [NNNN](NNNN-….md)
**Date.** YYYY-MM-DD
**Amends.** what it changes — or "nothing"

## Context
## Decision
## Consequences
## Open questions
```

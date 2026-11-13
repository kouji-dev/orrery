# 0131 · Memory does not grow with time: the replay ring has a byte budget, and a screen sends what changed

**Status.** accepted · 2026-11-12 (the user, in session: "we need to keep it bound to the least possible it should
not grow by time at all")
**Date.** 2026-11-12
**Amends.** `plans/08-protocol-transport.md` (the replay ring is bounded by a count); decision
[0002](0002-declarative-ui-tree.md) (how a changed node goes out).

## Context

Measured on harness 0.4.0 ([the audit](../audits/2026-11-12/memory.md), item 109): with `/extensions` or `/ps` open,
the host's private memory rose about 1.3 MB every 10 seconds (10.3 to 25.8 MB in two minutes), stopped when the panel
closed and was never given back. With nothing open it stayed at 10.2 MB.

Three things combined:

- the panel was sent whole every second, its list of 22 extensions included, whatever was on screen;
- `View::put` sent a node whether or not it had changed;
- the replay ring kept the last 8192 frames, and a count bounds nothing when one frame is 130 KB.

## Decision

1. **A live session's replay ring is bounded by bytes as well as by count.** `Hub::new` makes a ring of at most
   `REPLAY_RING_FRAMES` (8192) frames and `REPLAY_RING_BYTES` (4 MiB) as held in memory, whichever is reached first:
   a frame counts for its text plus 16 bytes for each JSON value in it. The
   oldest frames go first; the newest frame is always kept, whatever its size.
2. **A superseded state update takes no slot.** In that ring, a `STATE_DELTA` made only of `replace` ops is merged
   into the frame before it when that frame is the same kind, by the rule the per-client coalescer already uses: a
   later `replace` drops the earlier op on the same path. The merged frame carries the first `seq` it stands for in
   `merged_from`, and the ring's earliest `seq` is read from there.
3. **`orrery replay` is unchanged.** `Hub::with_capacity` keeps every frame as it was published, with no budget and
   nothing merged, because replay reads a whole session back from it.
4. **A node already on screen sends only what changed.** `View::put` and `View::notice` compare the node with the
   one on screen: nothing goes out when they are equal; otherwise one op per field that differs (an object is
   compared field by field, a list is replaced whole).
5. **The rule for every part of Orrery:** a structure that lives as long as a session is bounded by size, or it is
   not kept.

## Consequences

- An idle session with a clock on screen holds one frame for it, however long it sits.
- A client that fell further behind than the budget reaches is told `TooOld` sooner than before, and reads the
  session store, as it already did when the count was passed.
- A frame replayed from the ring may stand for several: its `merged_from` says where it starts. A client that saw
  part of that range applies the rest again, which is safe because every op in it is a `replace`.
- A test that reads the ring back and expects an intermediate value of a field that was replaced no longer finds
  it. It reads from a subscribed client, or from a hub made with `Hub::with_capacity`.
- Drawbacks: sizing each frame costs one pass over it when it is published; the size is an estimate, not a measure,
  and frames made of many small values leave the ring sooner than their text alone would say.

## Open questions

- Whether 4 MiB is the right budget. It was sized so the count stays the bound for ordinary frames.
- The other session-long structures the audit lists (item 90) are measured again after this, and bounded each in
  its own change.

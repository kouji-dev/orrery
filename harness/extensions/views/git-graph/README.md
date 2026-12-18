# Git graph

The branches and history of the agent's repository as a graph, in a tab (`[surface.graph]`, place `tab`). It runs
`git` in the agent's folder (`[requires] spawn = ["git"]`); reads pass `--no-optional-locks`, so an agent committing
at the same time is never blocked.

- **Both clients:** the local branches (the checked-out one marked `*`, its upstream and `ahead 1` / `gone`), then
  the last 200 commits of every branch with git's own graph lines, read again when a branch or HEAD moves (`live`,
  while shown). `r` reads at once.
- **The desktop** (`views/desktop.tsx`): each lane in its colour, refs as badges, a filter, and **Load more** (200
  more each time).
  - A press (or `↑` `↓`) picks a commit: its message, author, date, full hash (copy button), parents (a press picks
    one), its files with their letter and `+/−`, and the pressed file's diff (nsh's `DiffView`, as Changes draws it);
    Unified or Side by side is remembered in `[extensions.git-graph] diff` (`views/layout.ts`).
  - `ctrl` and a press on a second commit, or **Compare with …** in its menu: the files from the older to the newer
    and their diffs. `esc` clears the comparison, then the selection.
  - A right click, or `shift+f10` on the picked commit (`↑` `↓` walk it, `enter` runs, `esc` closes): Copy hash, Copy message, Compare, Create branch here…, Checkout (detached HEAD)…, Cherry-pick…,
    Revert…, Reset to here… (Soft, Mixed, Hard; Hard over uncommitted changes asks twice). A failed command shows
    git's message and what to do.

The logic is `views/graph.ts`; its tests (`pnpm test`) run the parsers against a double and the real git against a
temp repository. The desktop's headless cases are `harness/clients/desktop/tests/git_graph.rs`.

## Limits

- 200 commits at a time; the filter searches only those read, in subjects (not bodies), authors and hash starts.
- A terminal shows the graph only: no details, diff, compare, menu or filter there.
- No diff for a binary file or one over 4 MB; a merge is shown against its first parent.
- The menu is placed where the click was (near the bottom edge it can be cut); by `shift+f10`, under the header.
- Writes run in the agent's folder while the agent may be working there. No rebase, merge, tag or branch delete.
- Copy needs the app's clipboard command; on failure it says so.

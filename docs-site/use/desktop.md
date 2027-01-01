---
title: Orrery Desktop
section: Use
order: 6.7
---

# Orrery Desktop

Orrery Desktop is the app that runs every agent in one window. A **session** is a terminal: it runs your shell, or an
agent's CLI if you pick one. Sessions sit in **folders** you name, and keep running when the window is closed. It
runs on Windows 10 and 11 and on macOS (Apple silicon). Its setup is one file, `config-ade.toml`
([every key](../reference/config-keys.md#config-adetoml)).

It replaces the old ADE (the `orrery-ade` app): an installed old ADE updates to it by itself.

From a checkout it runs with `pnpm desktop:dev`
([manual testing](https://github.com/kouji-dev/orrery/blob/main/harness/docs/manual-testing.md)).

## Install

| System | What to run | Where it goes |
|---|---|---|
| Windows 10 and 11 | `Orrery_<version>_x64-setup.exe` from the [releases](https://github.com/kouji-dev/orrery-releases/releases/latest) | `%LOCALAPPDATA%\Programs\Orrery`, for your user, no administrator needed |
| macOS, Apple silicon | `Orrery_<version>_aarch64.dmg`: drag Orrery to Applications | `/Applications/Orrery.app` |

The installer brings `orrery` (the harness) with the app, and Orrery's own extensions beside it (`extensions\`):
the agents' launchers (Claude Code, Codex…) and Performance, so an agent starts before anything is
installed. Views such as Files and Changes come from **Extensions**, each at its own version.

- **Limits:** an update replaces that `extensions` folder whole; an extension you installed yourself lives in
  `~/.orrery/extensions` and is never touched. Its own copy wins over the one beside the app.

To remove it on Windows: **Settings → Apps → Orrery → Uninstall**. Your setup (`~/.orrery`) stays.

## The window

| Part | What it holds |
|---|---|
| Top bar | The mode (**Agent** or **IDE**), previous and next session, [**Comments**](#comments) while a comment is open, the Needs-you bell, the theme button (dark or light), Machines, Add-ons, Settings, then the window's minimize, maximize and close. In IDE mode the open folders are here, one tab each: its name, how many sessions it holds, a dot for the strongest state among them, and its **✕** (the folder and its sessions stay). A [pinned folder](#pin-a-folder) comes first, with a pin where the ✕ is. |
| Session strip | Under the top bar, in IDE mode: the tabs of the folder in front (a session, a group, a web page, a view), then **N more** (the folder's sessions that are not open) and `+` (a new session in this folder). |
| Rail (left) | Your folders, one row each: its initial, the strongest state of its sessions, its name, how many sessions it holds, and [its line](#a-line-for-a-folder-and-for-a-session). A press shows the folder (and puts its tab back in the top bar when it was closed). Pinned folders, places and the others are in [groups](#groups-in-the-sidebar). `+` in the header opens New session in the folder in front; the caret beside it has **Shell in ~** and **New folder**. Typing a letter, or `/`, filters by a folder's name or its sessions' names (`esc` clears it). In both modes. |
| Centre | The session: its terminal, or Orrery's own conversation. Its header shows what runs in it, its name, directory and branch, [its line](#a-line-for-a-folder-and-for-a-session), what a waiting agent asked for, [**Comments**](#comments) while it has an open one, and a button for each view that applies to it. |
| Panel (right, inside the pane) | The view a header button opened, one at a time. Each pane of a split has its own. |
| Bottom pane | The views placed below (`[layout] below`); with none, there is no bottom pane and the session runs down to the bottom strip. |
| Bottom strip | One line: what runs, what needs you, folders and sessions, the machines, the directory and `keys` on the left (a message takes the directory's place for the few seconds it shows); footer views take the rest, ending at the right. Performance there reads `cpu 4%  memory 1.3 GB  6 processes  frame 6 ms  details ›` in the same type; **details** (or a press on the figures) opens its processes in a dialog: the totals, then every process in a table you sort by pressing a column's header. |

- **IDE mode**, the default, docks the panes, puts the folders' tabs in the top bar and the sessions' strip under it.
- **Agent mode** shows one agent, large. The side and bottom panes open from the agent's action bar.
- The mode you pick is saved as `[layout] mode` (`"ide"` or `"agent"`) in `config-ade.toml`, and the next start
  opens in it.
- A border between two panes drags. Released, the sizes are saved in `[layout.size]`.

### Starting

The window opens at once, on the loading screen: the Orrery mark, one line saying what the app is doing, and a
moving bar. The line follows the real steps, in order:

1. **Finding the service…**, then **Starting the service…** when it is not running yet (the background service
   that keeps your sessions; with `--node` there is nothing to start), then **Connecting…**.
2. **Reading your sessions…**
3. **Restoring 2 of 3 sessions…**: each running session's terminal attaches again.
4. **Loading the views…**
5. **Checking your extensions for updates…**, then **Updating Files 0.2.1 (1 of 2)…** for each installed extension
   the list has a newer version of. `[updates] extensions = false`, or **Settings › Updates › Extensions**, stops it.

Then the screen fades into the window. The title bar's strip and its three buttons work all along. On a cold start
(the service had to be started or replaced) the screen stays at least 3.2 seconds, so the mark plays once; on a
warm start (the service was already running) the window shows as soon as it is ready.

- **Slow:** after 5 seconds on one step, the line says what it waits for: **Running the daemon service…** until the
  service answers, then with the seconds ("Waiting for your sessions to come back (7 s)…"), and **Open the log file**
  shows under it.
- **Failed:** the screen says what happened and what to do, in the service's own words ("Could not reach the
  node at …. Start it with `orrery node up`. Then press Retry."). **Retry** (or `enter`) runs the start again
  without restarting the app; **Open the log file** and **Quit** sit beside it. When the service itself refused to
  start, the screen gives its first line; the log has it all.
- **Orrery needs an update to start:** the first check of every start. The app runs the `orrery` that ships beside
  it; when that one is missing, does not run or is from before the desktop app, the app stops there and **Download**
  opens getorrery.dev: install Orrery again, then open it. Limits: an `orrery` elsewhere on your `PATH` is never
  checked or changed (the app does not use it); with `--node` the check is skipped.
- **A service from before an update:** after Orrery updates, the background service an earlier version started is
  another build. With no session running, it is replaced at once, silently. With sessions running, the app restarts
  it on its own and starts each session again, continuing its agent's conversation when its agent can
  (`[updates] service = "restart"`, the default). The footer then says
  `service updated · 5 sessions continued, 2 started again`.
  - It waits while an agent is working or asking you something: the footer says
    `service update waits for 2 agents to finish · Restart now: Commands › Restart service`. **Restart service** in
    Commands does it at once.
  - While the older service stays (waiting for agents, or `"ask"`), the top bar keeps a chip,
    **Service is older · waiting for 2 agents** and **Restart now**, which restarts it at once. It goes when the
    service is replaced. In a narrow window it shows **Restart now** only; the rest is in its tooltip.
  - With `[updates] service = "ask"` nothing restarts on its own: the footer says the service is older, and
    **Restart service** does it when you choose. Until then, what the older service cannot do is not shown.
  - Limits: a restarted session loses its screen and scrollback; a plain shell starts fresh in its folder and a
    program left running in it ends; Codex and Gemini continue the *last* conversation in the folder, which may be
    another session's when two share a folder; a terminal that belongs to no session is closed and not started
    again; a service on another machine is never restarted from here; if the new service does not start, the footer
    says why and the sessions start once it does (**Restart service** tries again); the chip counts only this
    computer's agents, and **Restart now** does not ask first: the agents it waited for stop where they are.
- **An older service is running:** a background service started by an older Orrery (an `orrery` from before the
  desktop app) cannot run this app's sessions. With nothing running in it, the app replaces it (**Updating the
  background service…**). With sessions in it, or when it will not say, the app asks first: **Orrery needs to restart
  its background service. 1 running session will end.** and **Restart**. Limits: those sessions end and are not
  brought back; a service given with `--node` is never replaced (update Orrery on that computer).

**Limits:**

- **Extensions update at a start only, and only safely.** A newer version in the list of an extension installed
  from it is updated; a linked folder, a built-in one and a newer build of the same version are left to
  Extensions. One that asks for a permission it does not have waits for your consent there; a wider scope of a
  permission it already has is not seen. The list has 4 seconds to answer: offline or slow, the start updates
  nothing and says nothing. A failed update is said once the window is up and the extension stays as it was. It
  adds one read of the list to every start.
- **"Loading the views…" ends when the views are listed**, not when they are drawn: a view can still be building
  when the window shows.
- **A terminal that never attaches holds the start 20 seconds at most;** its pane says why once the window shows.
- **Cold or warm is told by the service's start:** when the app hears it had to start (or replace) the service, the
  mark plays its 3.2 seconds; otherwise the window shows as soon as it is ready, which can be a flash of the screen.
  A service started by another window a moment before counts as warm.
- **A broken app build** (the window's own code fails to load) still shows the old error dialog, not this screen.
- **Closing the window before the service connects quits at once:** there is nothing running to ask about yet.
- **No colour or reduced motion:** the bar is a still line; without colour the screen is grey.
- **The light theme is not designed yet:** the screen takes the theme's colours, but its grid and glow are drawn
  for the dark one.
- **macOS is written and not yet run.**

### When `config-ade.toml` does not read

The app opens whatever is in the file. When a hand edit slips or a crash cuts the file, the app shows your last setup
that did read, and the footer says so until the file reads again:

> config-ade.toml is not read: line 41: expected "=". Showing your setup from 14:32.

- **Open the file** opens it with your computer's app for it. Save it fixed, and the line goes within about a second: your folders,
  sessions and tabs are read again, and nothing that runs is stopped.
- **Use that setup** puts that last setup back into the file. The one that did not read is kept beside it as
  `config-ade.unreadable-<number>.toml`, so your edit is not lost.
- **✕** hides the line until the file changes again. The footer's notices keep it.
- With no earlier setup kept, the line says **Showing the defaults.** and has **Open the file** only.
- A file of a folder you trust (`.orrery/config-ade.toml`) that does not read is skipped: **Your own setup applies, and open tabs are
  not saved** until that file reads, since tabs of its own sessions may not be listed.
- **A key Orrery does not know** is ignored, and a notice names it (three at most, then how many more). The rest of
  the file applies.

**Limits:**

- **One earlier setup is kept,** in `config-ade.last-good.toml` beside your file, never for a folder's file. It is
  written again after each change that reads: it is no history.
- **Nothing is saved while your file does not read:** tabs you open or move, settings and folders are not written.
  New session and Delete refuse before they do anything, with the reason. Tabs you opened meanwhile stay open and are saved
  once the file reads.
- **Nothing acts by itself either:** no error report is sent, no update is looked for or installed, and no service
  restarts. The file may be the one that said no. The same while a trusted folder's file does not read.
- **The machines of the last good setup still connect.**
- **A value only a newer Orrery knows** counts as a file that does not read. An unknown *key* does not.
- **An unknown table or top-level key turns error reports and updates off,** and an unknown key in `[feedback]` or `[updates]` that one, until
  you fix it: it may be an "off" with a slip in it.
- **A file cut exactly between two rows still reads,** with fewer sessions, and is taken as it is.
- **An empty file** does not count as read when the setup before held anything. To start afresh, delete the
  file and restart the app.
- **The files set aside are never cleaned up,** and the earlier setup stays when you delete your file. Delete them when you
  no longer need them: they can hold what your setup holds, keys included, and a synced or committed `~/.orrery` takes them along.
- **Use that setup may leave error reports, updates or sending feedback off:** when the file that did not read had a changed
  line about them, it may have been an "off". The notice names what is off; Settings turns the first two on again, and
  removing `url` under `[feedback]` the last.
- **A session or a shell with an unknown key in its row does not start, and is not saved from the app,** which says the key: a slip in `machine` would run
  its agent on this computer.
- **Send feedback refuses while `[feedback]` has an unknown key,** or the file an unknown table: it may name another inbox.
- **A session you removed from the file by hand** while it runs here keeps its tab until you close it.

### The title bar

The top bar is the window's title bar: there is no system caption above it. Drag its empty part to move the window;
a double press there maximizes it or brings it back. The window resizes from its edges and corners, and Windows'
snapping (Win+arrows, dragging to a screen edge, the layouts shown over maximize) works as for any window. The three
buttons at its right end minimize, maximize (restore while maximized) and close. Close, Alt+F4 and the taskbar's
close all ask first while sessions keep running ("Close the window · N sessions keep running"); with none running
the window closes at once. On macOS the system's traffic lights stay at the bar's left, and the app draws no buttons.
The window cannot be made smaller than 640 by 400 points.

- **Limits:** the 640 by 400 minimum is in points, so on a small screen at a high scaling it can be most of the
  screen; at that size the top bar shows its icons only and the sidebar folds away.

### Sessions and folders

**New session** (the strip's or the rail's `+`, a folder's **New session here**, or `ctrl+space t`) always opens the dialog:

- **Name** (optional): a name is made from the directory or the shell when you give none.
- **Folder**: one of yours (the one in front now is picked, whichever way the dialog opened: a key, Commands, a button), or **New folder…** typed in place. Every session is in a folder.
- **Machine**: only while another machine is connected, or when **Machines › Open** opened the dialog (it is then
  picked). The session is saved and started there (`machine` in `[[sessions]]`); on another machine type its
  **Directory** (Create says so when it is empty: this computer's home is not that machine's). Edit session keeps the
  machine a session has.
- **Directory**: your home folder unless you type another, or pick one with the folder button beside it ([Choosing a
  path](#choosing-a-path)). Any directory; the session's folder has none.
- **Branch** and **In a new worktree**: only when the directory is a git repository. The worktree is made beside
  the repository (`<repo>-worktrees/<branch>`, or your **Worktrees folder**) and the session starts in it.
  Another branch than the one checked out always goes in a new worktree: the switch turns on and stays on, because
  the app never switches the branch of your directory. Limits: to work on that branch in the directory itself,
  switch it there first (`git switch`), then open the dialog; after a click on the switch, Return presses the switch
  again (it has the focus), it does not create.
  **+ New branch…** proposes your **Branch template** until you type in it. The list has two groups: **Local**, the
  branches in the repository, and **Origin**, the branches of `origin` that are not here yet. One from Origin needs
  **In a new worktree**: git makes the branch there, following origin's.
- While Orrery checks which agent CLIs are on your computer, every agent's card in **Run** is dimmed with a turning
  ring and cannot be picked; the shells can. When the check ends each card says its own state: a card to pick, or
  dashed with "not installed". The cards all settle together: the check answers once, for every agent.
- **Account**: only for an agent that can have [several](#two-accounts-of-one-agent).
- **Run**: your shells first (the default one picked, or your default **Run**), then the agents installed. With an
  agent: **Model**, **Effort** and an optional **First prompt** (Orrery asks before typing it into the
  agent: look first whether the agent asks something, such as whether to trust the folder. It
  asks once the agent is ready for text, or after 10 seconds, and never over another dialog; a prompt that could not be
  sent is on the clipboard). An
  extension can open the dialog with a first prompt filled in (Backlog's **Start in a new session**); it shows even on
  a shell, and Create then asks you to pick an agent or clear it.

**New session defaults** (Settings › New session, `[new-session]` in `config-ade.toml`; each unset is the
behaviour above):

- **Run** (`run`): a shell or an installed agent New session starts picked on; **Default shell** clears it. Only
  agents installed on this computer are offered; a saved one that is gone stays in the list as `(not here)`.
- **Model** (`model`) and **Effort** (`effort`): shown when **Run** is an agent that lists them (Claude Code does,
  Codex does not); New session opens with them picked, and you can still change them there. **default** clears one:
  the CLI's own model, no effort added. Changing **Run** clears both.
- **Branch template** (`branch`): proposed for a new branch, like `agent/{name}`; `{name}` is the session's name in
  lower case, each run of other characters a `-`.
- **Worktrees folder** (`worktrees`): where a new worktree goes, as `<this>/<branch>`; `{repo}` is the repository's
  folder, a leading `~` your home folder. Default `{repo}-worktrees`.

A row saves when it changes (a field on `enter` or when you leave it); a value the file refuses is said under its row
and nothing is written.

**Limits:**

- They apply to sessions made after the change; **Edit session** ignores them and keeps a session's own.
- `{name}` needs a typed name: with none (the made-up name does not count), a template with `{name}` proposes
  nothing until you type one.
- A **Run** naming an agent not installed here, or a shell no longer in `[[shells]]`, falls back to the default shell;
  a **Model** or **Effort** that agent does not list falls back to its default. New session says so once while the
  app runs, with the fix. The file cannot check a launcher's id, a model or an effort, only that `run` is not empty.
- **Model** and **Effort** apply only while New session runs **Run**'s agent: pick another card and it starts on that
  CLI's default. There is one model and one effort, not one per agent.
- A resumed or continued agent, and **Edit session**, pick again: nothing of them is saved with the session.
- **Origin** lists what git already knows: nothing is fetched, so a branch pushed since your last fetch is missing. Only
  the remote named `origin` is listed, and a branch that is also local shows under Local only.
- An Origin branch with the same name on two remotes is refused by git: make it in a terminal.
- A relative **Worktrees folder** (`wt`) is refused: start it with `{repo}`, `~` or a drive.
- A branch template that is no branch name once `{name}` is put in (a space, `..`, a trailing `/`) is refused.

The caret beside the `+` has the one shortcut: **Shell in ~** starts a shell in your home folder at once.

Organizing:

- **Rename a folder**: press its name twice, or `F2` on the selected row; `enter` keeps it, `esc` does not.
  **Rename a session**: **Rename** in its tab's menu, typed in the tab. A running session keeps running under the
  new name. When an agent or an extension renames one, the footer says who did it, with **Undo** for 8 seconds; when
  one asks to show a session while you type, the footer offers **Show** instead of changing your tab
  ([Agents in the app](../automate/agents-in-the-app.md)). Limits: such a line never replaces an Undo of your own
  (it goes to the footer's notices); Undo does nothing once the name changed again.
- **Remove duplicate sessions**: in a folder's menu. It removes each later session with the same folder and the
  same agent, on the same [account](#two-accounts-of-one-agent), as an earlier one; **Undo** in the footer saves them back. Limits: shells never count; a duplicate with
  a tab open stays (close the tab, then again); undone sessions go to the end of the list; two paths match only
  when they are spelled the same, apart from slashes and a trailing slash. An import never adds a session that is
  already there, by the same rule.
- **Closing the last open folder** leaves the window empty until you open one; it stays closed after a restart.
- **Edit session…** (a session tab's menu): the same dialog, filled in. A new directory, branch, shell or program
  applies when the session restarts; **Restart now** does it on Save.
- **Move a session**: **Move to folder** in its tab's menu. Drag a folder to put it above another one of its
  [group](#groups-in-the-sidebar), or into **Pinned** to pin it (the top bar follows); `esc` cancels a drag.
- **New folder**: the caret's menu; type its name in place.
- **Delete folder** (not a [pinned one](#pin-a-folder): unpin it first): its sessions move to the folder `home`. **Undo** shows in the footer for 8 seconds, with the
  sidebar hidden too.
- **Delete session…** (a session tab's menu): a stopped session goes at once, with **Undo** in the footer for 8
  seconds, which puts it back where it was in its folder, with its line and its [comments](#comments). A running one asks first, since stopping it cannot be undone.
  One with a comment that was never sent asks too.
  A session New session made a worktree for (`worktree = true` in its `[[sessions]]` row) always asks, and says what is
  in the worktree: files git ignores there, such as `.env`, which go for good, and commits git calls not merged, which
  keep the branch. The tick **Also remove its worktree and branch** (off) shows once it has looked. Ticked, the session
  stops, the app looks again (something changed: it deletes nothing and asks again), then runs `git worktree remove <dir>`
  and `git branch -d <branch>` in the repository's own folder. Meanwhile its pane reads **Being deleted**, and nothing
  starts it, changes it or deletes it a second time. The footer says the branch's last commit:
  `git branch <branch> <commit>` brings it back.
- **One rule for deleting:** what can be put back goes at once and offers **Undo**; what cannot (a running terminal
  ends) asks first.

**Limits:**

- **Undo of a deleted session** brings back the session, not its tab: open it again from the strip's **N more**.
  A newer Undo replaces the one shown; dismissed or after 8 seconds it stays deleted. A session made since with the
  same name makes Undo fail, and it says so.
- **Deleting a session leaves its worktree and branch** on disk unless you tick **Also remove its worktree**, and
  the tick is only offered for a worktree New session made (`worktree = true`); a session written by hand or imported
  has none: remove it with `git worktree remove` in a terminal.
- **There is no tick, and the question says why,** when removing the worktree would lose something or git would refuse:
  - files not committed, commits on no branch, or files marked `skip-worktree` or `assume-unchanged` that are on disk
    (git does not look at them, so whether you edited them is not known);
  - another repository inside it, an ignored folder included (a bare one, with no `.git`, is not seen);
  - on Windows, a junction (`mklink /J`) to a folder outside: git would empty that folder;
  - another session in it, a submodule, a bare repository, another machine, more than 500,000 files;
  - a session with no branch in its row, one a repository's own file sets, or a key in your `config-ade.toml` Orrery
    does not know.

  **Delete** then removes the session and leaves the worktree.
- **The branch stays** when it has commits that are not in what the repository's own folder has checked out (on another
  branch, only pushed, or squash merged: they count as not merged), or when `git branch -d` refuses it. Delete it with
  `git branch -D <branch>` if you mean it.
- **Windows: a folder in use is not touched.** When a program still runs in the worktree or has one of its files open,
  the session is stopped and kept, every file stays, and the footer names what is in use: close it, then delete again.
  A program that opens a file while git deletes is not seen, and on macOS and Linux a program you started there
  yourself loses its folder.
- **On a very big repository the tick can come seconds after the question,** and removing 45,000 files starts with
  about 4 seconds of looking whether one is in use. **Delete** does not wait for the first.
- **A worktree session has no Undo:** it always asks, because the tick cannot be undone.
- An older app does not know `worktree` in a session row: it ignores it with a notice, or, older still, does not start.

- **Every session is in a folder.** A session with none (written by hand, imported, or left by a deleted folder) is
  put in a folder named `home`, made first in the list when missing. Deleting `home` while sessions would land in
  it makes it again.
- **The first start after an update rewrites `config-ade.toml` once:** sessions that had no folder get
  `folder = "home"`, and the folders that had a tab open get `open = true`; the others stay in the sidebar.
- A session cannot be dragged onto a folder: use **Move to folder**.
- The sidebar no longer shows a session's branch or ports: they are in its pane's header.

### Two accounts of one agent

Claude Code, Codex and pi each keep their settings, their conversations and their sign-in in one folder. Give each account
a folder of its own, and a private and a work session run at the same time.

1. In **New session**, pick the agent under **Run**. **Account**, below it, shows the folder it uses now.
2. **Add an account**: type its name (`Work`). **Its folder** is filled in beside the usual one (`~/.claude-work`); change it
   to use a folder you have already. **The one you use now is called** is optional, and is **Usual** when empty.
3. **Sign in** adds the account and picks it. **Create** opens the agent, which asks you to sign in, in its own terminal.

GitHub Copilot and Gemini CLI keep their settings and conversations in the folder, but their sign-in does not move with it. Their
added accounts use a **key** of their own. Orrery asks for it at each start and never keeps it, so you type where it comes
from, in **Where its key comes from**:

| Type | Example | Then |
|---|---|---|
| A command that prints the key | `gh auth token --user me-work` | For GitHub Copilot, with the accounts you signed `gh` in to. A password manager's command works too |
| `$NAME` of a variable | `$WORK_GEMINI_KEY` | For a key from Google AI Studio, say. Set the variable for your user, then close Orrery and open it again |

Type the variable's name, never the key itself. **Add account** asks for the key once, and adds nothing when it does not
come, or when it is the key of another account. Under the boxes you then read its folder and its source:
`~/.copilot-work · key from gh`.

The first time Gemini CLI starts in a new folder it asks how to sign in: **pick the API key**. Its Google sign-in is one
for the whole computer, so the session would not be on the account its header names.

From then on New session shows a box for each account (arrows move the pick), and the folder picks the one it used last.

- **Which account a session uses** is in a tag in its pane's header, in its tab's tooltip, beside **Edit session…** in its
  menu, and in **Go to**. The tag is that of the running program: an edit shows there after the restart.
- **Edit session…** changes it. That restarts the session, and starts a new conversation: the old one stays in the other
  account.
- **Not signed in yet** is said under the boxes. The session can be created; with a first prompt it cannot, and the prompt stays
  in the dialog.
- **Settings › New session › Accounts** lists them, with **Remove**. A row of the file that breaks a rule says why there.
- **An agent that creates a session** gets the account it runs on itself, else the folder's. When it names another one, the
  window asks you first.

A session never starts on another account than its own, and New session never picks another for you. When the folder's last
one cannot be used (its row was removed, renamed or broken), it says why and **Create** waits until you pick. An agent whose
own account cannot be used is refused a new session, with why.

When a session cannot start, its pane reads **Not started**, says why, and has the button for it, over **Start session**. The
reason goes when what it names has changed:

| Why | Press |
|---|---|
| The account's folder is not there | **Make it** (empty: you sign in again), or **Edit session** |
| Your file has no account of that name | **Edit session**, or **Open config-ade.toml** |
| The account's key could not be had: its command failed, printed no key or took over 10 seconds, or its variable is not set | Put right what it says, then **Start session**; or **Edit session**, or **Open config-ade.toml** |
| The agent's extension does not know accounts | **Add-ons** |
| The session is on another machine | **Edit session** |
| A repository's own file names the account | **Open the file** |
| Orrery's service is older than the app | **Restart service** |

By hand, in [`config-ade.toml`](../reference/config-keys.md#config-adetoml):

```toml
[[new-session.accounts]]
agent  = "claude"
name   = "Work"
folder = "~/.claude-work"

[[new-session.accounts]]   # an agent whose account needs a key
agent  = "copilot"
name   = "Work"
folder = "~/.copilot-work"
key    = ["gh", "auth", "token", "--user", "me-work"]   # or "$WORK_KEY", a variable

[[new-session.accounts]]   # optional: a name for the usual one
agent  = "claude"
name   = "Personal"
usual  = true

[[folders]]
name    = "payments"
account = { claude = "Work" }

[[sessions]]
name    = "payments-api"
folder  = "payments"
run     = "claude"
account = "Work"
```

**Limits:**

- Claude Code, Codex, pi, GitHub Copilot and Gemini CLI, on this computer, in the desktop app. Cursor has no accounts.
- **GitHub Copilot and Gemini CLI were not tried with two accounts.** What Orrery sets for them comes from what is known of
  their variables. Check the first session of an account in the agent itself.
- **A key is in the environment of everything its agent runs,** tests and scripts too.
- **Two keys of one person are not noticed,** nor a key of the person your usual account is signed in as: Orrery cannot read
  the sign-in Copilot and Gemini CLI store. Only the same key twice is refused.
- Nothing says before a first prompt whether the key is accepted: the agent says it.
- **A key that changes reaches a session at its next start.** A variable set after Orrery was opened is seen once Orrery is
  opened again.
- A key's command runs without a shell (no pipe, no `$NAME` in it), in an empty folder, for 10 seconds at most.
- If you set `GEMINI_CLI_HOME` yourself, an account's folder must be outside that one.
- **Orrery keeps the name, the folder and where a key comes from,** never the key. It never reads the sign-in: "signed in" is what the agent says of itself. Two
  folders signed in to the same person are not noticed.
- **An account is a whole folder.** Settings, permissions, MCP servers and conversations of one are not in the other. A new
  one starts empty.
- **Keys of your environment are taken away on an added account,** such as `ANTHROPIC_API_KEY`, for everything the agent runs:
  else that key would pay. The footer names them the first time. A test that needs one does not find it: put it in the
  project's own file. The usual account starts as before, and a key there still wins.
- A company's managed settings, and a project's settings that name a key, hold in every account. A sign-in of the computer
  (AWS, Google Cloud, Azure) is not taken away.
- **A Console sign-in without a key is not kept apart by Claude Code.** Adding an account refuses when it sees one; making one
  later, in either account, reaches both and signs the claude.ai one out.
- **pi, GitHub Copilot and Gemini CLI do not say whether they are signed in:** nothing warns you before a first prompt.
- A name has 1 to 32 characters, and is used once for each agent. **Usual** is the word for the account you had before: no
  added one takes it. A name for that one cannot be one that sessions or folders still use: they would move to it. A folder cannot be the usual one, another account's, or
  inside or around one of those.
- Written by hand, an account is not checked as the dialog checks it. A session with `account` and no `run` does not start.
- **Remove deletes nothing on disk.** To sign out, do it in the agent first. Sessions on it do not start until you pick another
  account for them.
- A folder of a repository's own list does not remember an account.
- `claude --continue` typed by you in a shell reads the usual folder.
- **Orrery opened from a session on an added account does not know a `CLAUDE_CONFIG_DIR` (`CODEX_HOME`,
  `PI_CODING_AGENT_DIR`, `COPILOT_HOME`, `GEMINI_CLI_HOME`) you had set yourself:** that session replaced it. The usual account is then the agent's default
  folder, and its row says so; an added account on your own folder is not noticed. Open Orrery from outside its sessions.
- **Before going back to an older version:** it does not start a session on an added account. Remove its `account` line there.

### Sessions an agent or an extension makes

An agent in a session, or an extension, can create and remove sessions
([Agents in the app](../automate/agents-in-the-app.md#create-a-session)). A new one starts in a tab at the end of its
folder's strip; the tab in front and your keys stay. The footer says who and what, for 8 seconds:

- `Session “checkout-fix” created “refunds-api” · Codex, high`: **Open** shows it, **Undo** stops and removes it.
- `Session “checkout-fix” created 3 sessions`: one line per caller while it shows; **Undo** removes all three.
- `Session “checkout-fix” deleted “scratch”`, or `… deleted 2 sessions`: **Undo** puts back what the line names; a
  session whose name was taken meanwhile comes back with a number.

Its first prompt may be sent with no press, or wait in the **Send to …?** question
([when](../automate/agents-in-the-app.md#create-a-session)).

The window asks you when callers have made more than 5 sessions in 10 minutes or 20 in a day (**Create**), or deleted
more than 3 in 10 minutes or 20 in a day, and before a caller deletes a session that runs or has its own worktree (**Delete**).
**Cancel**, **Esc**, **Enter** or a press outside say no, and a yes counts from half a second after the question shows, so a press meant for something else never gives it. No caller starts an agent that an extension of
the repository declares.

A pane's header shows what runs in it after the directory and branch: the agent, then the model and effort it was
started with (`Codex · gpt-5.3-codex · high`), for your own sessions too. A narrow pane cuts it first; the whole of it
is its tooltip.

**Limits:**

- **One no holds for every caller for 10 minutes** for what is over a limit; one caller can use the day's twenty.
- **The counts start again with the app,** and no setting changes them.
- **A caller that can write files can place an agent's own settings in a folder you work in, then start a session
  there.** A worktree also runs the repository's own hooks.
- **Model and effort are not saved with the session:** after a restart the header shows the agent alone.
- **Undo lasts 8 seconds** and is not offered while your own Undo shows. The line stays in the footer's notices.
- **Nothing is removed from disk:** not a folder, a worktree or a branch.

### Groups in the sidebar

| Group | Its folders |
|---|---|
| **Pinned** | Those you [pinned](#pin-a-folder) |
| **Apps** | Those [an extension fills](#a-folder-an-extension-fills), pinned or not. A pinned one is first and has a pin in its row |
| **Others** | The rest |

A group with no folder has no name, and with nothing pinned and no app the list has no name at all. Inside a group the
order is yours: drag a row. The top bar, Go to and the lists of folders have the same order.

| Drag | It |
|---|---|
| A row over one of its own group | moves there (**move here**) |
| One of **Others** over **Pinned** | is pinned there (**pin here**) |
| One of **Pinned** over **Others** | is unpinned there (**unpin here**) |

With icons only, a thin line stands between two groups.

**Limits:**

- The groups are these three: you cannot name one, fold one or change their order.
- An app moves only among the apps, pinned ones among pinned ones.
- A group with no row takes no drop: pin the first folder from its menu. A drag does not scroll the list.
- No key moves a folder above another one.

### Pin a folder

A pinned folder stays open: its tab is first in the top bar, in every start, and opening or closing another folder
does not move it. Its row is in **Pinned**, over the others. Where the ✕ was, its tab has a pin, which is not a button.

| By | How |
|---|---|
| Mouse | Right-click the folder's tab or row (or its row's **⋯**) and press **Pin**. **Unpin** is in the same place. Or drag its row into **Pinned**, once it has a row, and out of it. |
| Command | **Commands** (`ctrl+space`, then `:`): **Pin or unpin the folder in front**. |
| Key | It has no key until you give it one: `[keys.bind] pin-folder = "ctrl+alt+home"`, or Settings › Keys. |
| File | `pinned = true` on the folder's `[[folders]]` row, taken at the next start. |

To close or delete a pinned folder, unpin it first: its ✕ and **Delete folder** come back. **Delete folder** reads
**unpin first** while it is pinned. Renaming and dragging work as before.

When the tabs do not fit, a pinned one is 48 points wide, its folder's initial and the pin, with the name, the number
of sessions and `pinned` in its tooltip.

**Limits:**

- The pin holds the folder: its sessions and tabs close as before.
- Two pinned folders with the same initial look alike in a crowded bar until the tooltip.
- Pinned folders that do not fit even small are in **Every folder** (the **⌄** at the strip's end), marked with a pin.
- Agent mode has no folder tabs: the pin shows in the sidebar only.
- A folder a repository's `config-ade.toml` sets cannot be pinned (**Pin** reads **set by the repository**), and a
  `pinned` written there is ignored.
- No agent and no extension can pin or unpin a folder, or see which one is pinned.
- The pin is a rule of the app, not a lock: a program that can write your files can remove it.
- Orrery Desktop 0.30.21 ignores `pinned` and can close or delete the folder; a version before it does not start
  with the key. 0.30.21 and earlier also refuse the whole file when `pin-folder` is in `[keys.bind]`.

### A line for a folder and for a session

A folder's row says what the folder is, and a session's header says what the session is for. Write the line yourself, or
leave it to what the app already knows. No agent and no model is asked for it, unless you say yes to
[your agent writing them](#lines-your-agent-writes).

| | Its line, the first there is | Where it shows |
|---|---|---|
| Folder | What you wrote · what your agent wrote · the folder its sessions share (`~/code/payments`; on another machine `mac-mini · /home/me/code`) · **In 3 folders** · **No sessions yet** | Under its name in the sidebar, in its tooltip, in Go to |
| Session | What you wrote · what your agent wrote · the title its agent gave its window | In its pane's header, in its tab's tooltip, in Go to, and in Needs you once it is done |

- **Write a folder's:** right-click its row or its tab, **Description…**, and type it under the name.
- **Write a session's:** right-click its tab, **Description…**, and type it in the header.
- `enter` saves, `esc` leaves it as it was, and an empty line goes back to what the app knows.
- **By hand:** `description` on the folder's `[[folders]]` row, and `[layout.lines]` with the session's `id`.

```toml
[[folders]]
name = "payments"
description = "Card payments and refunds"

[layout.lines]
s-7f3a = "Rework refunds"
```

While no folder has a description, rows are 28 points high and the folder's line is in the tooltip. Once one has, yours
or one your agent wrote, every row has two lines and is 44 high.

A session that waits for you shows its question in the header, beside the bell: **Asks:**, then the agent's own words
when it gave them (**Asks: Claude needs your permission to use Bash**). Your line may stand beside it. The agent's title and a line your agent
wrote do not: a program or a model chose those words, and they would stand next to the answer.

**Limits:**

- Two-line rows fit 17 folders in 800 points instead of 27. No setting keeps the old height once a folder is described.
- Your line is 120 characters at most. A longer one written by hand in the file is cut at 300.
- The narrowest sidebar shows about 24 characters; the tooltip has the rest.
- The sidebar has no line for its sessions, and its filter does not look at folders' lines. Go to does.
- A title is the program's: it can be wrong or old, and not every agent sets one. One that only repeats a path, the
  agent's name, the session's or the folder's is not shown.
- The title is read when the session's state changes, so it can be behind the one in the terminal.
- A shell and Orrery's own agent have only the line you write. So does a stopped session.
- A session in a worktree of its own does not count for the folder its sessions share.
- **Description…** needs the full sidebar: with icons only, or in a window too narrow for it, the footer says what to do.
- What a repository's `config-ade.toml` sets is not changed here: the items read **set by the repository**. Its
  folders' descriptions show; a `[layout.lines]` in it is ignored.
- A line you change in the file by hand shows at the next start.
- The lines are in `config-ade.toml`: whoever you share that file with reads them.
- Orrery Desktop 0.30.21 names both keys in a notice, ignores them and keeps them in the file. A version before it does
  not start with them.

### Lines your agent writes

The agent you already use can write the line of a folder and of a session. It is off until you say yes:

- Right-click a folder, or a session's tab, and press **Describe it with your agent…**.
- Or **Settings › Your agent › Use my agent**.

The first press opens a dialog that says what is sent, to which company, when and what pays. **Cancel** sends nothing and
writes nothing. After **Use Claude Code** the folder or session you pressed is described at once.

| For | What is sent |
|---|---|
| A session's line | Its first prompt (1,000 characters at most) and its last answer (2,000) |
| A folder's line | The first 4 KB of its `README.md` or `README`, and the first prompts of up to 5 of its running sessions |

Orrery starts your agent's own program, with no tools and in an empty folder, and gives it the text. The program sends it
to its company on your own sign-in. When a variable makes the program use a key or another service, the dialog and the page
name it (`ANTHROPIC_API_KEY`, `CLAUDE_CODE_USE_BEDROCK`): then that pays, not your plan.

**When it writes,** in that dialog and in Settings:

| Choice | A session's line is asked for |
|---|---|
| **When an agent finishes or asks** | Each time it is done, or needs you and gave no words of its own |
| **When a session starts** | Once, the first time it works |
| **Only when I ask** | Not by itself: only when you press **Describe it with your agent** |

From a menu the dialog starts on **Only when I ask**, from Settings on **When an agent finishes or asks**.

A folder is asked for once by itself, with the first of its sessions. **Describe it with your agent** asks again, for a
folder or a session. **Descriptions by your agent**, in the folder's menu, takes one folder and its sessions out: nothing of
them is sent, and the lines written before are not shown. A written line's tooltip ends with `Written by Claude Code`.
**Description…** replaces it with yours, which your agent never writes over.

The item is dimmed with the reason: **set by the repository**, **off here** (its folder is taken out), **you described it**
(clear your description first), **on another account** (your agent is asked on your usual one), **not running** (a stopped
session).

**Which agent for which work** gives an agent, a model and an effort to **Simple work** (these lines) and to **Hard work**
(nothing uses it yet). *default* is what the agent's extension proposes: `haiku` at `low` for Claude Code's simple work.

By hand, in your `config-ade.toml` ([every key](../reference/config-keys.md#config-adetoml)). Naming the agent is the yes:

```toml
[new-session.ask]
agent = "claude"
lines = "finish"        # or "start", "never"

[[folders]]
name = "client-x"
ask = false             # nothing of this folder is sent
```

What the page says when no line comes:

| It says | Do this |
|---|---|
| **No agent can answer yet.** | Install Claude Code: it is the only agent that can today |
| **Claude Code is signed out.** | Run the command it shows in a terminal and sign in |
| **did not answer when asked if it is signed in** | Open the page again; it asks each time |
| **Claude Code cannot answer.** | It is gone from this computer: install it, or turn the switch off and on to pick another |
| **Stopped asking after 3 failures.** | Read what the agent said (a plan used up, no network), then **Try again**, or wait 10 minutes |
| A line of `config-ade.toml` | Fix or remove that line: nothing is asked until then |

**Limits:**

- **Anthropic's terms are not settled for this.** A question counts against your Claude plan, and their terms limit what
  another program may send through a plan's sign-in. Read them before you turn it on.
- **Only Claude Code** answers: without it on this computer the menus have no such item. Only its sessions tell Orrery their prompt and
  answer, so a session of another agent gets no line (the footer says so); its folder can. A shell, Orrery's own agent and an
  extension's folder have no item.
- **Text goes to the company of the agent that writes,** also from another agent's session. The text of a session on another
  machine leaves that machine.
- **Keys are masked by their shape** (`sk-`, `ghp_`, `AKIA`, a value after `password`), and your home folder reads `~`. A secret
  in plain words is sent.
- **A line can be wrong.** It is a model's text, at most 80 characters, and a prompt or a readme can steer it.
- **While the window is hidden nothing is asked.** Shown again, each session that finished meanwhile is asked for once.
- **A repository's file has no say:** its `[new-session.ask]` is ignored, and its folders and sessions get no line.
- **A session's line goes with its terminal:** start the session again and it has none until the next one. The last 400 lines are kept,
  in `state/lines.json` of the Orrery home; delete the file to forget them.
- **One question at a time, 60 seconds each** (`timeout`, 5 to 300). Two windows take turns.
- **One line a minute for a session,** unless you press **Describe it with your agent**.
- **Your yes is for the agent's name in the file.** An extension you install later under the same name takes it over.
- **Turning it off** stops the questions that wait, not the one that runs. Lines written before are hidden, not deleted.
- **A readme that is a link out of the folder is not read,** nor one on another machine.
- **Closing the app** ends the program it asked. After a crash on macOS or Linux it runs to its end.
- **Your agent's own files may keep what it was asked,** by that program's rules. Orrery asks Claude Code to save no session.
- **No view, extension or agent can ask your agent this way.**
- Orrery Desktop 0.30.21 names `[new-session.ask]` and `ask` in a notice and ignores them.

### What Orrery asked your agent

**Settings › Cost** counts the questions Orrery asked for itself: how many, their tokens, their estimated price. It is empty
until [your agent writes lines](#lines-your-agent-writes).

- **Range:** **Day**, **Week**, **Month** or **Year**, up to now.
- **Five totals:** Tokens, Input, From the cache, Output, Estimated price. Under the price: `your plan is not billed`, how much
  of it is on your key, or `no price known`.
- **The chart:** tokens each hour, day or month, split by **Who asked** or **Model**. Four have a colour, the rest are one part. The
  arrow keys step through the bars and say each one.
- **Questions:** 50 a page, the newest first: when, who asked, for what, the model, the tokens, the price, and why one failed.
  **Who asked** narrows the list.

The record is on this computer, in `usage/ask.jsonl` of the Orrery home: one line a question, never its text, nor the name
of the session or the folder. To clear it, close the app and delete `ask.jsonl` and `ask-days.jsonl`.

**Limits:**

- **Your own sessions are not counted,** nor an agent that a view starts by itself. Your plan's page has the whole of it.
- **The price is your agent's own estimate,** as if you paid with a key, on the day of the question. An agent that gives none has no price here.
- **`≈`** marks tokens the agent did not report: they are counted from the text's length.
- **An account signed in with a key** that no variable shows is taken for a plan.
- **Old days lose their list.** Past 4 MB the oldest days are kept as totals only, for 400 days.
- **Failed questions count too:** they may have been paid for. One that says no usage is counted with no tokens.
- **No spending limit, no export,** and no week before this one.
- A question of another window shows when the page reads again.
- A record over 32 MB is not read, and the page says so: delete the file.

### A folder an extension fills

An extension can have a folder of its own: its row is in the sidebar's **Apps**, with the extension's icon, and its page fills the window
with no session and no tabs around it. **Browser** has one, for a page you keep open all day.

The first one comes by itself, open and pinned, when you install the extension or turn it on, or when an update brings it:
the footer says **Browser has a folder now** with **Open**. A number at the end of its row is the page's own (a count of what is new).

| You want to | Do this |
|---|---|
| Name it | Right-click its row, **Rename**. It still knows which extension fills it |
| Close it | **Unpin**, then the tab's ✕. The page stops; it loads again when you open the folder |
| Another one | In a web page beside a session, press the folder button of its bar, **Give this page a folder** |
| Be rid of the only one | **Turn off Browser**: it turns the whole extension off. **Undo** in the footer, or **Loaded** in Extensions, turns it on |
| Be rid of one of several | **Unpin** if it is pinned, then **Delete folder**. **Undo** brings it back with its page |

An extension can make more folders by itself, behind what you look at. The footer says it, `Browser made the folder
“Grafana”`, with **Open** and **Undo**.

**Limits:**

- **Turning the only one off turns off all of the extension:** its panes beside sessions close too. The app asks first when it has some
  open, or a file with unsaved changes.
- **No session goes in it:** New session and **Move to folder** do not offer it. **New session** pressed there opens for the folder of
  sessions you were in last.
- **It cannot be split.** To see a page beside a session, open it as a pane.
- **It works on this computer only,** and gets no session's folder.
- **Its page runs from the first time you open it** until its folder is closed, also while you look at something else: it takes memory, and
  a web page may play sound.
- **An update of the extension, or a change between light and dark, loads the page again.**
- **12 folders at most** for one extension.
- **No agent and no extension can pin, close or delete it.** One you deleted by hand from the file, for an extension that is on, is made again at
  the next start.
- **A repository's extension gets none,** and none shows while a repository's `config-ade.toml` sets your folders.
- **An extension that is off or removed** hides its folder and keeps its name taken; installed again, the folder is back.
- **Going back to Orrery Desktop 0.30.21** shows it as an ordinary pinned folder with the page as a tab. Sessions you put there move to
  `home` when the newer version opens again, and the footer says so. A version before 0.30.21 does not start with the key (`view`).

### A folder's own setup

A project can hold its own setup (`.orrery` in it: config, instructions, extensions). It loads only once you trust
the folder. When you bring a sidebar folder in front, the app asks, once a run, about each folder its sessions start
in on this computer; one with a setup that is not trusted gets a lasting line in the footer: **This folder's setup is
not loaded: `<folder>`** with **Trust**. **Trust** records it as `orrery trust grant <folder>` does; the footer then
says to restart that folder's sessions, since the running ones started without the setup. **✕** leaves it untrusted.

**Limits:**

- Nothing is trusted without the press, and nothing restarts by itself.
- Only folders on this computer are asked about; a session on another machine is trusted there, with `orrery trust`.
- Asked once a run per folder: a `.orrery` added later shows after the app restarts, or run `orrery trust grant`.
- One footer offer at a time: a restart's **Continue** or an earlier Trust line shown first keeps its place, and a
  delete's **Undo** shows over it while it lasts.
- An older service has no trust call: then nothing is offered.

### Tabs, panes and groups

- **Two levels.** The top bar's tabs are your open folders; the strip under it holds the tabs of the folder in
  front. A press on a folder (its tab, or its row in the sidebar) shows the tab it showed last.
- **Open a session** from **N more** at the strip's end (the folder's sessions that are not open), a pane's
  switcher, or **Go to**: it opens in its own tab, under its folder (and starts when it is stopped). If it is open
  already, that tab shows. Nothing replaces what a tab holds.
- **Closing a folder's tab** (a [pinned](#pin-a-folder) one has no ✕) takes it out of the top bar only: the folder, its sessions and its tabs stay, and a
  press on it in the sidebar brings it back as it was. Closing the last tab shown in a folder leaves the folder in
  front, empty.
- **Next / previous folder:** `ctrl+alt+pagedown` / `ctrl+alt+pageup`, in the top bar's order (pinned first). Tab cycling (`ctrl+pagedown` /
  `ctrl+pageup`) stays inside the folder in front.
- **A tab holds one pane, or a group of two or three**, side by side or stacked. Make a group with **Split
  right** / **Split down** (a pane's … menu), **Open beside the current one** (a session's menu), or by dragging
  a tab onto a pane's edge. **Move to a new tab** takes a pane out. A double press on a
  group's tab renames it.
- **The top-left of a pane switches its session:** press the name, pick another (type to filter). A session shown
  in another pane swaps places with this one. **New session…** at the foot starts one in this pane.
- **Closing a tab or a pane never stops a session.** The pane's ✕ closes the pane; a tab closes with its last
  pane. `ctrl+alt` + an arrow moves between panes.
- **The pane you press has the frame, what you type and the pane keys** (`ctrl+w`, `ctrl+alt` + an arrow), a session's
  terminal, Files or another view alike. A menu, a question or a screen takes the keys while it is open and gives them back.
- **A view's tab:** a view that opens as a tab (Git graph, Pull requests, Review, Search, Worktrees, Backlog) opens
  in one tab of its own, filling the centre, by its key (leader `h` for Git graph), **Go to**, **Commands**, or
  **Open view** in a pane's … menu, which lists the ones that apply to that session (Git graph only in a
  repository). Opened again, the same tab shows. Its title names the session it was opened on (`Review · api`);
  opened again from another session, it moves to that one and its title says so. Its ✕, `ctrl+w` / leader `w`, Close others and Close to the
  right close it; tab cycling and `alt+N` reach it.
- It all comes back at the next start: the open folders (`[[folders]] open`), the pinned ones (`pinned`), the one in front (`shown`), each
  folder's tabs and groups and the tab it showed last (`[[tabs]]`, `shown` once per folder); a view's tab is not.
- **Many tabs:** in both strips they shrink to 96 points each (the name ends in `…`, its tooltip says it whole). When even that is too
  wide, the top bar first gives its strip the room of **Previous** / **Next** and the words of
  the mode switch (their keys and Commands still reach them), then shows only the tabs that fit.
  The wheel over the strip moves along them, the shown tab is always in view, and **⌄ N** at the strip's end (N: how
  many are not drawn) lists every tab, the shown one checked: a press shows it.

**Limits:**

- **No tab is ever drawn cut or under a button:** a tab that does not fit whole is left out of the strip, never
  half-shown. In a very narrow window, one tab and **⌄ N** may be all the strip holds.
- **The wheel moves a whole tab a notch**, not smoothly; a touchpad's swipe adds up to one.
- **A view tab's title keeps the name it had** when its session is renamed: open the view again from the session.
  Opened from something that is no session (a Files pane, another view tab), the tab keeps the session it had.
- **A view tab reads the session its title names**, running or stopped (a stopped one's folder). When that session
  is closed, the view says so in the footer rather than show another session's data: open the view again from a
  session's tab.
- **Dragging a tab** onto the strip lands it among the tabs drawn; to move one past them, drag it in steps or use
  the tab's menu.
- The old ADE only scrolled its strip; the menu of every tab is this app's.
- **A view's tab is saved** in `[[tabs]]` as `view = "<extension>:<view>"` and comes back after a restart. One whose
  extension is no longer installed is left out, and the footer says which (its notices keep the line). When the
  window starts before the list of views is known, every saved view tab comes back, titled by its key. An older app
  refuses a `config-ade.toml` with `view` in a tab. One tab per view: a view cannot show two sessions side by side.
- **A view's tab is never in a group:** dragged onto a pane it stays a tab, and nothing drops onto it.
- **A tab is under the folder of its first session;** a view's tab and a web page alone under the folder they were
  opened in (`[[tabs]] folder`). A group may
  hold sessions of other folders: it stays under its first one's.
- **One more row:** the session strip takes 28 points of the terminal's height.
- **Folder tabs are not dragged:** reorder the folders in the sidebar. Agent mode shows neither strip.
- **Open view on a stopped session:** the view reads the last running session focused until this one runs.
- No session focused yet: the view shows its own empty state.

### A web page beside a session

A pane can show a web page: the app your agent is building, its docs, a pull request. The web pane is the **Browser**
extension: install it from Extensions. Its pane and its globe are the extension's.

- **Open one:** the globe on a session's header (the extension's `browser.open` action). The page opens in a pane right of that session, in the same tab.
  In a tab that already has three panes, or is a column, it opens in a tab of its own.
- **Its bar:** Back, Forward, Reload (Stop while a page loads), the address, History, Give this page a folder, Open in
  your browser, Comment, close.
- **A folder of its own:** the folder button copies the page's address into a new folder, named by its title. The pane stays
  where it is. Right-click the folder and press **Pin** to keep it first ([A folder an extension
  fills](#a-folder-an-extension-fills)).
- **The address:** type it and press Enter. `localhost:3000` becomes `http://localhost:3000`; any other name gets
  `https://`. A lock marks an `https` page, a globe an `http` one, a warning a page that did not load. While you
  type, the pages this pane already showed that match are listed under the address: press one to go there.
- **A file or folder of this computer:** type its path (`C:\site\index.html`, `/Users/me/site`, `~/site`) or
  its `file:///…` address, or give it to the `web` command. The app serves the file's folder (or the folder itself)
  to the pane, read only, and the bar shows the `file:///…` address with a file mark. A folder shows a list of its
  folders, then its files, by name: press one to open it. The page's links and assets work inside that folder.
- **History:** the pages this pane showed, newest first, the current one marked; **Clear this pane's history** is
  at the bottom.
- **Its keys, while the pane is the focused one:** `Ctrl+L` selects the address, `Ctrl+R` reloads, `Ctrl+H` opens
  History, `Alt+Left` and `Alt+Right` go back and forward, `Ctrl+M` turns comments on and off, `Esc` puts the page's
  address back, closes History, ends comments or stops a load.
- **Comment on it:** [Comment on a page](#comment-on-a-page).
- **Its tab:** a web pane alone in a tab names it by the page's title (its address until the page gave one).
- **A page that did not load:** the pane says which address did not answer and why, with **Try again**. A path that
  does not exist or cannot be read says so with the path.
- **Move it:** it is a pane like any other. Drag its header to the top bar, or drop a tab on it, as in
  [Tabs, panes and groups](#tabs-panes-and-groups).
- **It comes back:** a web pane is saved as its address in `[[tabs]] panes` (a file as its `file:///…` address), and
  writing the address there by hand opens the same pane.

**Limits**

- **A file of this computer is served alone.** Opening `notes.html` shows that file and what it loads from its own
  folder; the folder is not listed (open the folder itself to browse it). A name that starts with a dot (`.git`,
  `.env`, `.ssh`) is never served, in a folder you opened either. A local page cannot send requests or forms to
  another site. What it still can: read any other file under its folder that is not hidden, and leave through a
  link or an image address, so do not open a page you do not trust from a folder that holds private files.
- `http`, `https` and files of this computer only: another scheme is refused with "Only web addresses (http or
  https) and files on this computer open in a web pane.", in the pane and from the `web` command.
- Without the Browser extension (removed, or turned off in Extensions) the pane says it is not installed, with a
  button to Extensions; the globe and the `web` command say so too. Install it again and the pane opens where it was.
- Each open page is one more running view: it keeps its process while its tab exists, even hidden.
- A file's page sees only the folder it was opened from: a link or an asset above it (`../shared.css`) is refused
  with a page saying to open the folder that holds both. An absolute `/x.css` is read inside that folder.
- A page from the disk runs its scripts, and can read every file under its folder (a browser's `file:` page
  cannot). Any program on this computer that learns the pane's loopback address can read that folder while the
  app runs: the address holds a random token, never written to the log, and dies with the app.
- A page from the disk is served from `http://127.0.0.1:<port>`: its storage is shared by every local page and
  lost when the app closes (the port changes).
- A file is read whole and sent at once: a long video plays but may not seek. A folder with an `index.html` shows
  its list, not the page. No live reload: press Reload after a change.
- **Open in your browser** does nothing for a file: open it from your file manager.
- This computer only: a session on another machine has its files there, and they are not served.
- The app keeps a listening port on `127.0.0.1` from the first local page until it closes.
- Sign-ins and cookies are the app's own, apart from your browser's, and shared by every web pane.
- A page stays loaded while its tab is hidden: close the panes you no longer need.
- The page is hidden while a dialog, a screen or a menu is open over the window, and comes back as it was when
  that closes: it is a window of its own, and would otherwise stay lit and take the pointer under the dialog.
- While you type in a page, the page may keep a key the app or the pane uses. Press the pane's bar to give the
  keys back.
- The pane's keys are fixed: they are not in `[keys.bind]`. In a terminal, `Ctrl+L` and `Ctrl+R` stay the shell's.
- A click inside a page's own text gives the page the keys and leaves the frame where it was: Orrery does not see that
  click. Press the pane's bar to bring the frame to it.
- History is per pane, 12 pages, and forgotten when the app closes. A pane with no address yet is not saved, and
  neither is a page's title.
- While the next page loads, the last one is dimmed and takes no press.
- No downloads, no developer tools, no find in page, no zoom.
- Views (Files, Changes) keep showing the last session you were on while a web pane has the focus.

### Comment on a page

Press a part of the page your agent builds, and write what is wrong with it. The agent is told which part.

1. Press **Comment** at the end of the web page's bar, or `Ctrl+M`.
2. Point at the page: a frame and a name show the part, `button "Pay 12.00"`. Press it.
3. Write in the box, then `Ctrl+Enter`. Press the next part, or **Done**.
4. Press **Send** in **Comments** ([Comments](#comments)).

- **While it is on, the page gets no press.** The wheel scrolls it. `Esc` closes the box, then ends it; **Done**, the button and
  `Ctrl+M` end it too. A load of the same page does not.
- **Whose comment:** the bar says `to api`. That is the session in the tab; with several, or none, a list asks you. Press the
  name to change it.
- **Whole page** comments on all of it, also with no mouse.
- **On empty space** the comment is on the part around it, with the spot in percent.
- **The agent gets** the page's address, the part's element, its words, the words around it and a CSS path to find it.
- **A circle** with the number of comments stays beside each part and follows it. Press it to read and answer. **Hide
  circles** takes them off the page; a resolved comment has none.
- **From Comments,** press the comment, or **Open** in its card: the session, its page and the part come into view, and the
  circle is ringed.
- `2 not on this page now` in the bar: these parts changed or went. Press it for the list.

**Limits**

- **Not tried in a real window yet,** on Windows or on a Mac: that a press does not reach the page, that the box shows over
  it, and that no letter goes to a page that keeps asking for the keys. Until then, do not press a button that pays or
  deletes for real.
- **Pages of this computer only:** `localhost`, `127.0.0.1`, `[::1]` and files. Not on Linux, where no web page shows.
- **On a Mac** the page is blank while the box or a card is over it: what you comment on is quoted in the box. The press
  on the next part closes the box, and a second one takes the part.
- **Pressing Comment may close a menu that is open in the page,** and `Ctrl+M` does not work while the page has the keys. Write
  on the button that opens the menu.
- **One part each:** the inside of a frame, of a closed component and of a canvas.
- **Addresses that differ only by a value** (`?id=1`, `?id=2`) are one page here. A comment keeps no value of an address, and no
  password: **Open** shows the page without them.
- **Two equal parts with the same words around them** cannot be told apart: no circle, and the bar counts it.
- **100 circles on a page,** of one session. The bar counts the rest.
- **Words only:** no picture, file or line of code goes with the comment.
- **The page can tell** that some of its parts have a comment, never what it says. What a page says of its parts is its own
  word: look at the frame and the quote.

### Start, Stop, Continue

A session runs whether a tab shows it or not.

- **Stop** (the red square: a pane's header, a session tab's menu) ends its program and what runs under it, or
  Orrery's own agent and what it runs, and keeps the session. What detached itself goes on and is named
  ([What a Stop leaves running](#what-a-stop-leaves-running)). It asks first while an agent works or waits for you (a permission, a question): both end what
  it was doing. It does not ask for a shell or an agent sitting idle. A stopped pane shows **Stopped**, its directory and
  **Start**: its screen is gone.
- **Start** (the play button) starts it again, fresh.
- **Continue** (beside Start, for an agent whose CLI can) starts it resuming the agent's last conversation in that
  directory.

A session's tab shows its state on its icon: dimmed (stopped), a dot (running), a turning mark (an agent
working), a coloured dot (it needs you). A folder's row in the sidebar and its tab in the top bar show the
strongest state of its sessions.

It is all in `config-ade.toml` (`[[folders]]`, `[[sessions]]`), and writing the file by hand does the same
([Configuration keys](../reference/config-keys.md)).

### What a Stop leaves running

**Stop** and **Delete session…** end the session's program, and every program under it: a dev server your agent started
goes with it, and its port is free again. A program that detached itself from the session is not ended. Neither is one
with a window of its own, such as an editor. The footer names them for 8 seconds:

`payments is stopped. Still running: node, postgres.` **End them**

**End them** ends those programs too. It asks one with a window to close, so an editor can still ask you to save. The
footer then says what ended, or what still runs. The footer's notices keep the names, their process ids and the button,
until all of it has ended.

| You want | Do |
|---|---|
| A server gone with its session | **Stop**, then **End them** if it is named |
| A server that outlives its session | Leave the program in the terminal (`exit`) instead of pressing **Stop**, or start it detached (`setsid my-server &` on Linux) |
| A detached program that is not named | Start it without the variable `ORRERY_TERMINAL_RUN`, which says which session it comes from |

**Limits:**

- What ended does not come back: **Undo** of a delete brings the session back, not its programs.
- Programs in WSL and in Docker are not seen: neither ended nor named. The same goes for services and scheduled tasks.
- A detached program without `ORRERY_TERMINAL_RUN` (you or it removed it) is not named.
- A session that ends by itself, by `exit` or a crash, ends and names nothing. Deleting it before you
  start it again names what it left.
- A tool several sessions use (tmux, a Gradle daemon) is named by the session that started it first. **End them** ends it
  for all of them.
- An `orrery node` started in a session is neither ended nor named: it has sessions of its own.
- Windows ends a program at once. Linux and macOS give it 2 seconds to finish first.
- Windows: a console window opened from the session (`start powershell`) does not count as a window of its own. What
  runs in it is under the session, so it ends with it and is not named.
- Linux and macOS do not say which program has a window: one still under the session's program ends with it.
- A program with more rights than Orrery's service is named with no **End them**: end it with those rights. On
  Windows one that runs as another account is not named.
- On another machine, an older service there ends the program alone and names nothing.
- When the service cannot read the machine's programs, it ends the session's program alone, and the footer says so:
  `What it started may still run: Orrery could not read the list of programs.`
- At most 50 programs of a session are named; the rest are a number (`and 12 more`), and **End them** ends those too.
- Several sessions stopped together share one line. One that takes more than 5 seconds is told after the others.
- Once a machine's service has started again, or after 32 later stops there, it no longer knows what a stop left: **End
  them** then ends nothing, says so and goes. End those programs yourself.
- While the machine is not connected, **End them** says so and stays in the notices: connect the machine, then press it
  again.
- **Stop all and quit** ends the same programs, and nothing is named: the window is gone.

### The compact sidebar

The rail button of the top bar, or `ctrl+b` (anywhere but a session's terminal, which keeps it), narrows the rail to icons: one for each folder (its initial, a dot
for the strongest state of its sessions; its name, its line and its count in the tooltip). A press shows the folder. The choice
is kept: `[layout] rail = "icons"` in `config-ade.toml`. The filter, renaming and **Description…** need the full rail.

Above the icons the top bar keeps the Orrery logo. Point at it (or reach it with `tab`) and the open-sidebar button
takes its place; press it, or `ctrl+b`, and the rail slides open from the left while the logo stays where it is.

### Shells

**Settings › Terminals** lists the shells a session can run: add one (a name, the program, its arguments), pick
the default, or add one of those found on this computer with a press. With none, a session runs the system's
shell. They are `[[shells]]` and `[terminal] shell` in `config-ade.toml`. The program's file button picks it with the
system's dialog.

### Choosing a path

Every field that holds a path has a small button at its end: a folder for **Directory** (New session, Edit session)
and **Worktrees folder** (Settings › New session), a file for a shell's **Command**. It opens the
system's dialog, starting in the folder the field holds when that folder exists; what you pick replaces the field,
written with forward slashes (`C:/p/shop`). Typing still works the same. A picked **Worktrees folder** is saved at once.

**Limits:**

- The dialog shows this computer's files. On a session that runs on another machine the button is off; type the path
  as that machine reads it.
- Cancel changes nothing. A picked path is absolute: a `~` or `{repo}` you typed is replaced.
- Windows only for now: on macOS the button says the path must be typed.

### Sections in the sidebar

An extension's view can sit in the sidebar, in a section over the folders (`sidebar.top`) or under them (`sidebar.bottom`): a backlog, the pull requests waiting. It belongs to no session, so it shows whichever session you are on. Each section is a header with the view's title, and the view under it:

- **A press on the header folds it** to the header alone, and opens it again. The fold is kept (`[layout] folded`).
- **Each section has a set height,** a share of the sidebar (`30%`) or pixels (`240px`), 25% when the extension gives none. Set another in `[layout.height]`. The view scrolls inside its section, if it draws a scroll area; a view that does not loses what is past its height.
- **The folders and sessions stay in the middle** and fill what the sections leave. They always keep their header and three rows (of 28 points, or of 44 once a folder is [described](#a-line-for-a-folder-and-for-a-session)), and a [group](#groups-in-the-sidebar)'s name when there is one. When the sections ask for more than the rest, each is cut by the same share.
- **Several sections stack** at each end, in the order of `[layout] sidebar-top` and `sidebar-bottom`.

```toml
[layout]
sidebar-top = ["backlog:list"]
sidebar-bottom = []
folded = []

[layout.height]
"backlog:list" = "30%"
```

Limits:

- **A share follows the window:** a `30%` section changes height when the window does; a `240px` one does not.
- **A section is as narrow as the sidebar.** It is hidden with the sidebar, and not drawn in the icons-only rail or a window too narrow for the rail; its view keeps running, as any hidden view does.
- **The Layout dialog cannot move a view into the sidebar:** write `[layout]` by hand. A hand edit to `[layout]` takes a restart.
- **A view that has not drawn yet** shows an empty section.

### Views on a session

A view (Files, Changes, Review…) belongs to a session, not to the window. A button for it shows in the pane's
header when it applies: some always, some when the session's directory is in a git repository (Files, Changes,
Review), a shell or an agent. A plain shell in your home folder shows none.

- A press opens the view on the right, inside the pane; a second press, or its ✕, closes it.
- **Changes** opens as a dialog over the window: the changed files and the diff (no commit box: commit from the session). It fills the
  window; drag its right or bottom edge to size it (it stays centred, 640 by 360 at least, and goes back to the full
  size when the app restarts). Changes and Files follow the session shown, running or
  stopped: a stopped session's folder is read without starting it. `esc` closes it. A
  changed file pressed in Files opens it on that file.
- In **Files**, a changed file's name and the folders above it take its git colour. One press on a changed file
  opens Changes on it; a double press on any file opens it in the tab's **Files pane** (below).
- **The Files pane.** A file opens in one Files pane a tab, right of the session: the first file opens the pane, each
  next one is a sub-tab of it, with the file's own icon, its name, a dot while it is unsaved and a **✕**. A file
  already open is shown, not opened twice. The file is editable; `ctrl+s` saves it and `ctrl+shift+s` saves every
  open file. `ctrl+w` closes the shown file, and the pane when it was the last. Closing a file with unsaved changes
  asks first (**Discard** or keep it). The pane comes from the Files extension ([Panes](../extend/views.md#panes)); a
  tab saved by an older version with a file of its own opens as a Files pane with that file. Some files can show as
  more than text: [Table and Text](#table-and-text).
- **A Markdown file's outline.** A Markdown file opens on its preview; `alt+p` cycles Source, Preview and Both. Its
  headings are a column of ticks at the left of the text: point at them and the list opens; press a name and the text
  scrolls to it. From the keyboard, `ctrl+shift+o` opens the list with the keys: `↑` and `↓` move, typing narrows it
  by name (any case, part of a name is enough), `enter` goes to the heading and closes it, `esc` closes it.
  - **Limits:** nothing shows under two headings. Only `#` headings are listed (underlined titles, HTML headings and
    headings in code blocks are not); over 40 headings only the first two levels are. Not in Source: the outline is
    drawn over the preview, in Preview and Both alone. A name too long for the list is cut, and its full name is a
    tooltip on every row. The typed text is not drawn: an empty result says what was typed, and a blank filter lists
    all. In Both the list takes the keys from the Source editor while it is open; after `esc` the focus is off the text
    until you click it. A list opened by the keys stays open when the pointer leaves it, until `esc` or `enter`. The
    outline reads the text in the tab, unsaved edits included, and only the first 256 KB.
- **Changes** lists files as a tree (**Settings › Changes** or the switch in the dialog makes it a flat list:
  `[extensions.changes] list`) with each file's diff beside it. It only shows the changes: staging, commits and
  pushes are the terminal's or the agent's. A row's right-click menu has **Discard changes**, which asks first.
- Each pane of a group has its own buttons and panel.

### Table and Text

Install **Tables** from **Extensions**, and a `.csv` or `.tsv` file opens in the Files pane as rows and columns, with
the line each row has in the file. An extension that shows a kind of file is a **viewer**, and
[you can write one](../extend/views.md#show-a-kind-of-file).

At the end of the strip of files, the switch says how the file is shown:

| You see | Press |
|---|---|
| `Table` `Text` | One of them: this file changes at once, and every file with its ending opens that way from now on. The footer says so. |
| `Table` `Text` **▾** | ▾ for the list, when several viewers open this kind of file. None opens by itself until you press one. |
| **this folder's Grid**, on the switch and in the list | A viewer that comes with a repository. It never opens by itself, and a press shows that one file with it. |

**Show the file in front another way**, in Commands, goes to the next one. The first time in a run that a file opens in
a viewer you did not choose, the footer names it and offers **Text**.

By hand, it is a line for each ending in your `config-ade.toml`, taken as soon as you save:

```toml
[layout.open]
csv = "tables:table"   # <extension>:<pane>
tsv = "text"
```

In a table, the arrows, `page up`, `page down`, `home` and `end` move the picked cell, with `ctrl` `home` and `end` go to
the first and last row, and `ctrl+c` copies the cell on one line, its line
breaks as spaces (**Text** has the exact words). A match opened from Search is picked. A file opens again where you left it,
as a table and as text.

**Limits:**

- **Viewers only show.** To edit, press **Text**. A file with unsaved changes is text, and one you edited stays text
  after it is saved, until you press.
- **A viewer that goes wrong while it runs is not noticed.** Press **Text**: the switch is the app's and always answers.
  One that cannot start gives you Text by itself, with the reason in the footer; press its name to try again.
- **A viewer you turn off or remove** takes its switch along, and the file is text. Your choice stays for when it is back.
- **Size:** a viewer reads text up to 4 MiB and a picture up to 5 MiB. Text stops at the same 4 MiB.
- **By the last ending alone:** `plan.drawio.svg` is `svg`, and `Makefile` has none. No folders, no patterns.
- **A changed CSV opens as a table,** not on its changes: press **Text**, or use Changes.
- **Files' own keys** (find, go to a line) work while the file is text. `ctrl+w` closes it either way.
- **A table** takes the first line as its titles, guesses the separator from the first 10 lines and shows 200 columns at
  most. It does not sort or filter.
- **A repository cannot choose for you:** `[layout.open]` in its `config-ade.toml` is not read.
- **An agent** that opens a file opens it as you would see it. It cannot change your choice.
- **Memory:** a viewer is one more running view in each Files pane that has such a file, 256 MB at most each.
- **Orrery Desktop 0.30.21** names `layout.open` in a notice, ignores it and shows text; a version before it does not
  start with it.

### With the window closed

Closing the window stops nothing: the dialog says how many sessions keep running, and offers **Stop all and
quit**. Opened again, the app shows the same folders and sessions. A session whose terminal is gone (the computer
restarted) shows as not running and starts again when you open it: a shell in its directory, an agent with its
own CLI session when Orrery knows it.

A session shown again (the window reopened, reloaded or reconnected to its machine) draws its screen as the node
keeps it: the same screen and the last 500 lines of scrollback, never its output twice. When another window or
client is showing the same session at another size, the session keeps that size and its header says **sized by
another client**; type in it and it takes this window's size, as it does by itself when the other one leaves.

### From another terminal

A running session also opens in any terminal, here or on another machine: `orrery attach shop`. Ctrl+Q leaves it
running. `orrery attach --list` says what there is. See
[A session of the app](../automate/serve-attach.md#a-session-of-the-app).

### The tray

The tray icon's tooltip counts the running sessions and those that need you. Its menu lists the sessions whose
terminal is open, shells and agents alike, each with its state: the ones that need you first, then the running
ones, then those whose program ended. Choosing one brings the window forward on that session, its tab opened. Under
the list: **Open Orrery**, then **Quit Orrery**, which brings the window forward and asks what its **✕** asks: about
files not saved, then about sessions still running. A press on the icon opens the window.

**Limits:**

- **Nine sessions at most:** past nine, the last item reads **N more…** and opens the window.
- **A stopped session is not listed:** start it from its tab or its pane.
- **Windows only:** macOS has no tray menu yet.

### Menus

A right press opens a menu on: a session's tab (Close tab, Close others, Close to the right, then Rename, Description…,
[Describe it with your agent](#lines-your-agent-writes), Edit session…, Move to folder, Start / Continue / Stop, Delete session…), a group's tab (Rename group and the
Close items), a pane's … (Split right, Split down, Swap with…, Move
to a new tab, Open view ›, Reveal in file manager, Copy path, Start / Continue / Stop, Close pane), a folder
(New session here, Rename, Description…, Describe it with your agent, Pin, Remove duplicate sessions, Delete folder: on its row in the sidebar or its tab in the top bar), a
pane's view tab (Hide this view, Reload). A button's … (a pane's, a Needs-you row's) and the caret beside
**New session** open theirs under the button.

The app draws its menus, in its own look: an icon before each item, its key at the right (Rename: `F2`), a ✓ on
the one that holds, what removes or stops something in red, a dimmed item that cannot be chosen now. A menu opens
at the pointer, and above it or to its left when there is no room below or to the right. It shows over the views.

| Key | In an open menu |
|---|---|
| `↑` `↓`, `Home` `End` | move between the items (the dimmed ones are passed over) |
| `Enter`, `Space` | choose the item |
| `→`, `←` | open a submenu (Move to folder), go back out of it |
| a letter | the next item that starts with it |
| `Esc` | close the submenu, then the menu |

**Items from extensions.** An extension can add items to the menus of a session, a folder, a session's tab, a pane's view tab, the tab overflow and the caret ([the names](../extend/manifest.md#menu)). They sit at the bottom, under a rule, in their own group, icon then text, in the order the extensions are listed, and never replace one of the app's. A menu with many scrolls when it is taller than the window. An item whose extension is turned off is dimmed and says "stopped"; choosing it says how to start the extension in Add-ons.

A press outside, a press on a view, or another app taking the focus closes it, nothing chosen. A submenu also
opens when the pointer rests on its item. A dropdown (a Pick in a dialog or a screen) opens the same menu under
it, its choice checked; past ten choices a field over them keeps the ones that hold what you type.

### Arranging the panes

A view lives in the left, the right or the bottom pane. To move it:

- the **…** button at the end of a pane's tabs: move the shown view to another pane, left or right among its
  tabs, hide it, or show a hidden one;
- **drag** its tab onto another pane's tab row;
- the **Layout** command (`ctrl+space l`): every view with its place, for the keyboard.

Each change is saved at once to `[layout]` in `config-ade.toml`.

**Limits:**

- **A hidden view keeps running.** Bring it back with **Show <view>** in Commands, or with `ctrl+space g`, which
  shows every hidden view again.
- **A workspace file wins:** a `[layout]` in the folder's `.orrery/config-ade.toml` is over yours, so a change is
  written there when it has one.
- **Which view a pane shows is not kept:** a new start shows the first one in the layout's order.

### Orrery's own agent

Orrery's own agent is a conversation, not a terminal. It works in the session's **Directory**, or its new worktree: its
files, commands and git are that folder's, and so are its instructions, skills, settings and rules, as when you run
`orrery` there. In a subfolder of a repository, the repository is the project and the agent starts in the subfolder.

The top of the conversation says whether the project is [trusted](../work-safely/trust.md). Until it is, its own settings are
not loaded: trust it (the bottom strip offers it), then stop and start the session.

Beside what the terminal shows of it:

- **Attach a file:** the paperclip, or `@` typed in the message, lists the files of the agent's folder; type to
  narrow it, `↑` `↓` move, `enter` puts `@<path>` in the message, `esc` closes the list and keeps your text.
- **open changes →** on the edited-files card opens the Changes view.
- **Comments** you write on its work are sent as a turn, from [**Comments**](#comments). An older Review shows its own
  in a card above the message, with **Send review** and **Discard**.

**Limits**

- **A folder it cannot use is said in the tab**, with what to do: it does not exist, it is a file, or its settings do not
  load (the message names the file and the line). Put it right, then start the session again.
- **A new conversation each time:** Start, or the app opened again, does not go on with the last one.
- **Closing the window leaves it running**, like the other agents, but the app does not show that conversation again. Use
  **Stop all and quit** to end it.
- **Stop waits for it to end**, usually a few seconds: what it runs is stopped first. While it is still starting, or when the
  background service does not answer, it can take half a minute. A program that one of its MCP servers started may go on.
- **When it cannot be stopped, its tab stays and says why.** Press **Stop** again, or run **Restart service** (Commands) and then
  **Stop**. Until it has ended, **Delete** keeps the session and its worktree.
- **Not in a network folder** (`\\server\share`, or a drive letter mapped to one): its file tools do not work there.
- **On this computer only.** On another machine Orrery's agent runs in a terminal.
- **"Orrery's background service is older than the app":** run **Restart service** (Commands), then open the session again.

### Needs you

The bell lists every agent that waits for you, the latest first: one that asks a permission or a question, and one
that is done. A press goes to that agent, as Next session that needs you does: its pane comes in front, opened when
no tab shows it; you answer in its own tab. The dot on the bell is amber while a question
is open. A question stays until you answer it, also while other tools or sub-agents of the same agent go on; moving in
its prompt with the arrows is no answer. A reply that failed is listed too. A row that is done says what its session is
for ([its line](#a-line-for-a-folder-and-for-a-session)) and its folder, or its folder alone when it has none.

When an agent asks a permission for a tool its launcher lists (Claude Code: a command, a file edit or a web fetch,
told through its hooks), its row reads **"needs your
permission"** with the prompt's words under the name, and offers **Allow** and **Deny** on the right. A button
answers without opening the session: Orrery types the keys the CLI's prompt takes, which its launcher declares
([`answers`](../extend/launchers.md)). The rest of the row opens the session, as before. While an answer is on its
way, that row's buttons are off; the row goes once the agent moves on. If the question was already gone (you
answered in its terminal, or the agent moved on), the bottom strip says **"The question is gone: it was answered or
the agent moved on."** and nothing is typed. Any other failure says what failed, and to answer in the conversation.
The prompt's own dialog stays in the terminal and still takes its keys there.

A plan, a question, a tool of an MCP server or any other tool has no buttons: the row reads **"needs you"**, and a press
opens the session. When a plan comes while a permission's row is open, its buttons go and the row stays.

**Limits**

- **Claude Code only, for now.** Another CLI gets the buttons once its launcher declares `answers` and a hook of
  its says the wait is a permission and another names the tool; every other CLI's row has no buttons.
- **Claude Code asks little in its auto mode,** its default in the versions of late 2026: it decides on most tools itself, so
  no row asks and no button shows. **shift+tab** in its prompt changes the mode.
- **Only listed tools.** Claude Code's are `Bash`, `PowerShell`, `Edit`, `Write`, `NotebookEdit` and `WebFetch`; a new
  tool has no buttons until an update of the extension adds it.
- **After a prompt with no buttons**, that session shows none until you have answered it there and its tool finishes, you
  send the next prompt, or the turn is done.
- **Agents working in parallel in one session** often leave a row without buttons, and a row shows one prompt of several:
  open the session before you allow. A sandboxed command's network request names no tool of its own.
- **A machine with an older Orrery shows no buttons** until it is updated.
- **Allow and Deny go once another tool of that agent finishes, or once you moved in its prompt**: the question may have been answered elsewhere. The row stays;
  open it to answer.
- **The keys are the CLI's own, observed, not documented** (Claude Code: `1` allows, `esc` denies). A new version
  of the CLI can change them; then Allow or Deny types the wrong thing into its prompt. The launcher's `answers` is
  where they are corrected.
- **Allow once and Deny only.** "Always allow", or a refusal with a comment, is answered in the conversation.
- **One line of the prompt.** The row shows the hook's words, not the whole command, and cuts them to fit: open the
  session to read a long command before you allow it.
- **The launcher comes from this computer.** The keys are those of the launcher installed here for the session's
  agent; a session with no agent launcher (a shell, a command typed by hand) gets no buttons.
- **Another machine** answers the same way while it is connected; lost or reconnecting, the answer fails and says
  to answer in the conversation.
- **No button on the system notification:** its body carries the prompt's words; pressing it opens the session.
- **No key answers from the list:** it has no selected row.
- **A press can open a tab:** a waiting session with no pane open gets one, as from Go to; closing it again does not
  stop the session.

### Terminal colours

A session's terminal draws what the program asks for, as a terminal would:

- **The 16 colours** (`30`–`37`, `90`–`97`, their backgrounds, and `38;5;0`–`15`) use the app's terminal palette,
  one for the dark theme and one for the light, so they read on either.
- **256 colours and truecolour** (`38;5;n`, `38;2;r;g;b`, and the colon forms `38:2::r:g:b`) are drawn as given.
- **Faint** (`2`) blends the text's colour halfway toward its background, whatever the colour, as Windows Terminal
  does: PowerShell's inline prediction (`97;2;3`) shows a light grey after what you type. Italic, bold, underline,
  strikethrough, reverse and hidden are drawn too.

To check them, print each in PowerShell:

```powershell
Write-Host "`e[0mtyped `e[97;2;3mpredicted`e[0m `e[93mGet-Item`e[0m `e[90m-Path`e[0m `e[36m'a'`e[0m `e[91merror`e[0m `e[30;47mselected`e[0m `e[2;31mfaint red`e[0m `e[2;38;2;255;160;0mfaint orange`e[0m `e[38;5;238mgrey 238`e[0m `e[7mreverse`e[0m"
```

### The mouse in a session

A program that reads the mouse (Claude Code's clickable panels and links, `htop`, `vim` with `set mouse=a`, any
mouse-aware TUI) gets it in the session's terminal, as in Windows Terminal:

- **A click** of the left button (pressed and let go in the same cell), sent when it is let go, and the right
  button's press and release together; the right button opens no menu there.
- **A drag selects text,** as in a terminal whose program reads no mouse: `ctrl+c` or a right click copies it, and
  typing or the next press takes the selection away (that press is not sent to the program). `esc` takes it away too, and is not sent either. The program hears nothing of the drag.
- **Alt held at the press:** the drag is the program's, when it asks for it (`?1002`): a split's edge in tmux, a
  selection in vim.
- **Every move**, for hover, only when the program asks for that (`?1003`). A move inside the same cell sends nothing.
- **The wheel** goes to the program, a notch a line.
- **Shift** held: the mouse is the terminal's own again, with its own selection.

A program that does not ask for the mouse leaves the terminal as it was: a drag selects, the wheel scrolls back.
Closing and opening the window again keeps it: the node keeps the modes the program set.

**Limits:**

- Reports go in SGR (`?1006`) or xterm's first encoding; `?1005` and `?1015` are not spoken, and the first
  encoding reaches only column and row 95.
- The middle button is not sent (the window reports no press of it), nor the back and forward buttons.
- No focus reports (`?1004`), and no wheel-as-arrows on the alternate screen (`?1007`) for a program that does
  not read the mouse.
- The cell under the pointer is worked out from the terminal's size: at the far right of a wide terminal a click
  can land half a cell off.
- While the program reads the mouse, the wheel no longer scrolls back.
- **A drag's selection there is the app's own,** not the terminal's: it covers the rows on screen only (not the
  scrollback), counts a column as one character (a row with wide characters, CJK or emoji, is off by them), and its
  mark stays where it was drawn when new output moves the text.
- **The program's click arrives at the release,** not at the press: a program that acts on the press alone (a held
  button) reacts late. A program's own drag selection (Claude Code's) needs Alt.

### Links in a session

Hold `Ctrl` (`Cmd` on macOS) over a web address a session printed (`https://…`, `http://…`) or a mail address
(`mailto:…`): it is underlined, and a press opens it in your browser or your mail app. Without the key a press is
the terminal's, as always: it focuses and selects.

**Limits:**

- **Only `http`, `https` and `mailto`:** a `file:` address, a path or another app's scheme never opens.
- **Plain-text addresses only:** a program's hyperlinks (OSC 8, a link text over a hidden address) are not read; their
  text opens only when it is the address itself.
- **While a program reads the mouse** (see above), the press is the program's, `Ctrl` included.
- **Read from the screen as it is now:** scrolled back into the scrollback, the line under the pointer is not the
  one read; an address cut by the line's end opens only its first line's part; wide characters (CJK, emoji) before
  it on the line shift it.
- **The underline shows on the next move of the mouse** after `Ctrl` goes down.

### Find in a session

**Find in terminal** opens a find row over the top right of a session's terminal: from Commands, the pane's **…**
menu, the leader then `/`, or `ctrl+f` in the VS Code and IntelliJ keys while the terminal has the keys. Type, and
it counts the matches in the scrollback and the screen (`3 of 17`). `enter` or **↓** goes to the next, `shift+enter`
or **↑** to the previous (the last wraps to the first), **Aa** matches case, `esc` or **✕** closes the row and gives
the terminal its keys back.

**Limits:**

- **The view does not scroll to a match:** the terminal Orrery draws with has no way to scroll to a line or mark
  one. The current match is outlined only while it is on the screen; one in the scrollback is counted, not shown.
- **Outlined where the line would be at the end:** scrolled back by hand, the outline does not follow.
- **Counted when you type or step:** output printed meanwhile counts at the next `enter`.
- **Plain text, what the window holds:** no regular expression or whole word; the window's terminal keeps 1000
  lines (500 after the session is shown again); at most 10 000 matches are counted. A match cut by the line's end is not found.
- **`ctrl+f` stays the shell's in the Orrery keys** (it moves the cursor there): use the leader then `/`.
- **Wide characters** (CJK, emoji) before a match on its line shift its outline.

### Paste and drop

Paste in a session's terminal (`ctrl+shift+v` or `shift+insert`) with an image on the
clipboard and no text: Orrery saves the image as a PNG under `<ORRERY_HOME>/tmp/paste/` and types its path, as if
you had typed it, and an agent CLI that reads image paths (Claude Code) attaches it. Drag files, folders or images from your file
manager onto a session: their paths are typed, separated by spaces, also while the program reads the mouse. A path is quoted as the session's program
reads it: PowerShell's single quotes, cmd's double quotes, a POSIX shell's single quotes; an agent CLI gets it in
double quotes only when it has a space. Text pastes as one bracketed paste when the program asked for
one.

After a pasted image the bottom of the window says **Picture pasted** for 8 seconds, with **Comment on it**: the picture opens in
Files, and you [press the places you mean](desktop-extensions.md#comment-on-a-picture). Without Files, or with an older one, only the
path is typed.

What you paste or drop is only text: control characters are taken out, tabs and line breaks stay, so nothing hidden in
it can press a key or end the paste early.

### Text an extension sends to an agent

Review, Changes, Backlog and other extensions can send text to a session. The app shows it first, and
types nothing until you press **Send**. **Always** skips the question for that extension until the app closes, except
when there is something to look at first; then no key sends, only a press on **Send**:

- **The agent asks for a permission:** nothing is sent. Answer it in its tab, then send again; the extension keeps
  its text.
- **The agent needs you, and may be asking something:** the question says so. Look at its tab: the text and Enter would
  answer what it asks.
- **A plain shell:** the text runs as a command.
- **Hidden characters, a screen of empty lines, or a very long text:** the question says what you do not see. It shows the first 20,000
  characters, 2,000 lines at most.

A question takes no press in its first half second, so a click or a key meant for something else sends nothing. While
one waits for your answer, another text is refused and its extension keeps it.

**Limits:**

- **What was taken out is not shown,** in a paste or in a text sent.
- **Some agents do not say that they ask.** Only an agent whose launcher uses hooks (Claude Code) says that it asks for
  a permission. Others are known only by the bell or the notification they send, and some send none: look at the tab
  before you send.
- **After a bell or a notification, each send asks** until you type in the tab, also when the agent had only finished.
  After a permission, each send asks until the agent finishes its turn.
- **Several lines to a program that takes no bracketed paste** are refused: it would enter each line by itself. Your own
  paste is not refused and runs line by line, as in any terminal.
- **A new Orrery with an older background service** (or another machine's older one): only what the tab shows is
  checked. Restart the service to have both.
- **Files only:** text, links or images dragged from a browser or an editor are not taken; copy and paste them.
- **Windows only for images:** on macOS and Linux an image paste says so; drop the saved file instead.
- **PNG only:** an app that copies only a bitmap is refused with the fix (copy from the Snipping Tool or a browser,
  or save the image and drop the file). Images over 20 MB are refused.
- **The program must ask for bracketed paste:** agent CLIs, bash and zsh do; a program that does not hears nothing
  of an image paste.
- **Kept for 7 days:** pasted images older than that are removed when Orrery starts and at the next paste. One you commented
  on stays until its comments are cleared.
- **On this computer only:** in a session on another machine a paste of an image or a drop is refused (the file is
  here, not there).

### Typing in a session

`shift+enter`, `ctrl+enter` and `alt+enter` send Meta+Enter (`ESC` then `CR`), which Claude Code reads as a new
line in its prompt; `enter` alone sends. `ctrl`, `shift` and `ctrl+shift` with an arrow, `home` or `end`, and
`ctrl+backspace`, `ctrl+delete`, `shift+delete`, go to the program as xterm sends them (`ctrl+←` is `ESC [1;5D`).
`alt` with a letter is Meta with it (`alt+b` is `ESC b`, bash's back a word), unless the window binds that chord
(`alt+n` and `alt+d` under the VS Code preset). Every `ctrl` with a letter is the program's: Claude Code's `ctrl+b`
and a shell's `ctrl+w` reach it under every preset. `ctrl+_` and `ctrl+/` send undo (`0x1f`), `ctrl+]` `0x1d`,
`f1` to `f12` (but `f11`) and `insert` as xterm sends them.

A program that asks the terminal is answered: the cursor position and the device (`CSI 6n`, `CSI c`), the text
and background colours (`OSC 10`, `OSC 11`, so an agent picks its light or dark theme), and focus (`?1004`: `ESC [I`
when the session gets the keys, `ESC [O` when it loses them). A bell marks the session as needing you.

The caret blinks (every 530 ms) while the session has the keys, and stays lit while its program writes; out of
focus it is a hollow block. A program picks its shape and whether it blinks (`CSI n q`).

**Copy and paste**, as in Windows Terminal: drag to select, and the selection is copied when you let go (the footer
says Copied); `ctrl+c` copies it too (with nothing selected, `ctrl+c`
interrupts the program); `ctrl+v` pastes; a right click copies the selection, or pastes when nothing is
selected. A clipboard holding only an image pastes the saved image's path. When a program copies itself (Claude Code does, with the terminal's clipboard
sequence, OSC 52), the text lands on this computer's clipboard.

**Limits:**

- **Up to the program:** a shell reads Meta+Enter as Alt+Enter (PowerShell adds a line, bash does nothing);
  `ctrl+←` moves by a word only where the program binds it.
- **A key bound to a command wins:** under the VS Code preset `ctrl+enter` is Commit, not a new line,
  unless `[keys] terminal` lists `commit`.
- **Copy on select** overwrites the clipboard at every selection. Turn it off in Settings › Terminals, or with
  `copy-on-select = false` under `[terminal]` in `config-ade.toml`: `ctrl+c` and a right click still copy.
- **A `shift`+drag selection is copied once it rests** for a third of a second, not at the release: a pause in the
  drag copies what is marked so far, and the end copies again.
- **Selecting with `shift`+arrow** is the program's, not the window's: select with the mouse to copy.
- **A program that reads the mouse** (Claude Code, vim with `mouse=a`) gets the click and the right click; a drag
  selects text, and `alt` held gives the drag to the program.
- **The selection stays drawn after `ctrl+c`;** a second `ctrl+c` interrupts the program.
- **`ctrl+v` is always a paste:** a program that reads the SYN byte itself (vim's literal insert) does not get it.
- **A drag starts at the nearest character edge**, as in a text editor, not by cell: press on the left half of
  the first character to include it.
- **`f11` is the window's** (full screen), never the program's.
- **A colour query split across two writes** gets no answer; an agent then keeps its default theme.
- **Synchronized output (`?2026`) is ignored:** a redraw can show half drawn for one frame.
- **The title a program sets** (`OSC 0`, `OSC 2`) is not shown: the tab keeps the session's name.
- **A program cannot read the clipboard** (an OSC 52 query gets no answer): only its writes are honoured.
- **Windows draws the terminal in Cascadia Mono, a Mac in Menlo** (one font, so the caret sits on its cell); without
  it, the UI's font is used. Linux takes the system's monospace font.
- **The terminal's font size is fitted to its cells:** it is moved by under 1% (13 becomes about 12.97 in Cascadia
  Mono) so the caret and a program's highlighted cells stay under their letters at any scaling. A character the
  font lacks (some symbols, CJK, emoji) draws in another font, and the rest of that line can sit off its cells.

### Comments

What you write beside a line in Changes, Files or Review, on a spot of a picture, on a ticket in Backlog or on a part of a web page, is a **comment** of that session
([where to press](desktop-extensions.md#comments-for-the-agent)). It stays, sent or not, through a restart and a rename,
until you resolve it.

| Where | What it shows |
|---|---|
| **Comments** in the top bar | The number that waits to be sent, else the number where it is your turn (an agent wrote last, or stopped without an answer), else the number open; its tooltip says which. A press lists every session's, the newest comment first, one part for each session |
| **Comments** in a session's header, and in the Changes dialog's title | That session's only, from every view |
| **Commands** (`ctrl+space`, then `:`): **Comments**, **Next open comment** | The first list; the open comment after the last one shown, by file and line |

Both buttons are there only while a comment is open. The top bar's also shows when a session's comments cannot be read,
or belong to a session that is gone.

- **The list:** **Open**, **To send** and **Resolved** filter it. `↑` `↓` walk, `enter` opens, `esc` closes. A press
  brings the session to the front, opens the file at its line (a deleted line opens Changes) or the picture, and shows
  the comment over it. Where an agent wrote last the row says **your turn**, or **says it is done**; where it was sent the last
  comment and stopped without an answer, **the agent stopped**. Those rows come first in their session.
- **A comment and its answers:** who wrote each one, when, and whether it was sent. You are **You**. An agent has its
  session's name and the tag `agent`, an extension its title and the tag `extension`. Write in the field at the
  bottom; `ctrl+enter` writes it. While one of yours was not sent, it has **Edit** and **Delete**.
- **Send:** each session has its own **Send**. A question shows the whole message; `enter` or **Send** types it into
  the agent and presses Enter. Orrery's own agent gets it as a turn. The comments stay in the list and read **sent**.
- **Send to…,** beside **Reply**, asks another agent about one comment and its answers. It lists the agents that run in the
  same checkout; press one and read the question, as for every send. What you typed in the field is written first and
  goes with it. The answers of other agents go under their session's name, marked with `>`. The comment stays where it
  was and reads **sent 14:10 to web**; the other agent answers there, and **Show** opens it there.
- **The agent answers in the thread,** in its session's name, when you sent it the comment from this computer: the end of
  the message says how. Under the lines as they were, **Now** shows them as they are, or says that they did not change,
  are gone or cannot be found. When the answer comes in while the thread is open, nothing you read or type moves:
  **Show** unfolds those lines, and **New answer** goes to an answer that has no room in view. The bottom of the window says *Session “checkout-fix” answered 3 comments* for 8 seconds;
  **Show** opens the thread, or the session's list for several.
- **Resolve** takes a comment out of the open list. **Open again** puts it back. **Clear resolved**, under
  **Resolved** in a session's list, deletes them after a question.
- **Deleting the session** deletes its comments. When some were never sent it asks first; **Undo** brings the session
  and its comments back.
- **After the update,** what Review still held is here, under **Moved from Review**. Comments of a session that is
  gone show at the top of the list, with **Copy** and **Forget**.

**Limits:**

- **A comment is of a session on this computer.** It is not in the repository, and nobody else sees it.
- **Only you resolve one.** It never closes because the code changed. An agent cannot either:
  **says it is done** is its word, and the thread stays open. Look at the lines before you resolve. The view that shows
  the file says when they moved. When it cannot find them, Changes, Review and Files say
  *2 comments cannot be found here now*: press it for the list. One in a resolved thread that was not sent reads
  **not sent**: open the thread again to change it or send it.
- **The agent stopped is not “it failed”.** It ended its turn, was stopped or exited after your send. It may have answered
  in its terminal, or worked on something else meanwhile: look there.
- **An agent that does not say what it does** (a program that only rings, or says nothing) is not seen to stop: 10
  seconds after a send its comment reads *This agent does not say when it stops*, and no number counts it. Codex and
  Copilot were not tried. After you close and open Orrery's window, an agent that only reads as running has no stop
  known: the comment says **sent**.
- **Send to… reaches the agents that run in the same checkout on this computer:** no other worktree, no other computer. When
  none does, it says so.
- **What you sent to another agent is not sent to the comment's own one** until your next comment there, or until you pick it
  under **Send to…**.
- **Two agents never talk by themselves.** Each step is your send.
- **Now is read as you open the card, when the agent stopped without an answer, and after each answer,** not while the file changes. It shows 12 lines at most, and
  is not there for a deleted line, a file over 512 KB or one that is gone. Of a comment
  on more than 40 lines or 2,000 characters only that start is compared: it says so. In a low window it starts folded.
- **Between the lines of Changes and Review** an agent's answer shows 6 lines or 400 characters; **More** opens the thread.
- **Your turn stays until you write or resolve:** opening the thread does not end it. **The agent stopped** ends also when it works again. There is no notification for an
  answer; the agent's own *done* or *needs you* makes one.
- **An agent writes 3 times at most** in one thread before you send something of it again, and keeps 20 threads of its own open at most.
  [What it can do](../automate/agents-in-the-app.md) has the rest.
- **No answer comes back** from a session on another computer, from a terminal that is in no list of sessions, or while
  Orrery's background service is older than the app: the agent answers in its terminal. For one on another
  computer the comment says so.
- **The name on an answer stops mistakes, not a hostile program:** one that runs with your rights can write in a
  session's name. Do not take an answer as evidence.
- **A renamed file** loses its circles until it has its old name back. The comment stays in the list.
- **One session at a time:** there is no Send for all, and the question has no **Always**.
- **A stopped session** takes comments but no message: **Start** is beside the reason. An agent that is asking you
  something takes none either: answer it, then send. When a send is refused, the list says why and the comments stay
  **to send**.
- **A long message is cut at whole comments:** 20,000 characters or 2,000 lines, so the question can say *Send 34 of
  50*. Send again for the rest. Of one long comment for another agent, the first and the newest words go, and the question
  says how many older ones do not.
- **When a comment comes in while the question is open,** nothing is typed and the question shows the new message.
  Two windows that press **Send** at the same moment can still send the same comments twice, and the app closing right
  after a send can leave a comment that reads **to send** though it was sent.
- **Lines marked `>`** in the message are copied, from a file or from what an agent wrote before. The mark tells the agent they
  are not your words; it does not make them harmless. Read the message before **Send**.
- **`esc`, ✕ or a press elsewhere in Orrery closes it.** Another app in front leaves it open, and so does a press inside a web page: the keys stay with the comment until you close it. Words you had not written yet
  come back at the same place, until you close Orrery's window: they are not on disk.
- **The list and the card cover part of what is under them.** Nothing is resized for them.
- **Text only:** your words are Markdown, with no picture in them and no HTML. To show a picture,
  [comment on it](desktop-extensions.md#comment-on-a-picture). Rest the pointer on a link to see its address: its
  words can say anything. An agent's words are plain text: a link in them is not one to press.
- **On a web page** the list shows the session, then the page at the part
  ([Comment on a page](#comment-on-a-page)). **On a ticket** it opens the comment, not the ticket.
- **Comments cannot be read** (a damaged file, or one written by a newer Orrery): the list says which file and nothing is
  written over it. Fix or move the file.
- **A session that is not in this window's list** (a folder whose own setup hides yours, a row renamed by hand) shows
  under **Not in the list**: read and copy its comments, no **Send**.
- **Bounds:** 4,000 characters a comment, 200 comments under one place, 1,000 places a session. At the last one, press
  **Clear resolved**, then write it again.
- **An older Review** (before this version) keeps its own list: its button, **Review queue**, stays beside **Comments**
  while that holds something.

**Send feedback** in the bottom strip is something else: a note or a bug report to the Orrery team.

### Go to

**Go to** opens by its key (leader `f`; `ctrl+p` under the VS Code preset), from **Commands**, or with its button in
the top bar, right of previous and next session. In it, type part of a name to jump to a session, a folder, a view, a
command, or a file of the session's directory. Start with `>` for commands only, `@` for sessions, `#` for
folders. `↑` `↓` move, `enter` goes, `esc` closes. `ctrl+space f` opens it too.

- Each session's row ends with its state: its mark and a word (**running**, **working**, **needs you**, **stopped**).
  Typing the word finds the sessions in that state (`needs you`).
- A session is found by [its line](#a-line-for-a-folder-and-for-a-session), its folder, its directory and its
  [account](#two-accounts-of-one-agent) too, and a folder by its description.
- Picking a folder shows it, as a press on it in the sidebar does; **New session** in it is on its strip and its menu.
- **Limits:** the button gives way to the folder tabs when the top bar is crowded (as previous and next do): the key
  and Commands still open it. The state is the session's as the window knows it; for one on a machine that is not
  connected the row says that instead (`not connected` finds them).

### Keys

Every command has a key after the leader (`ctrl+space ?` lists them). The main ones:

| After `ctrl+space` | Does |
|---|---|
| `t` · `w` | New session · close what is shown |
| `1`-`9` · `n` `p` | Go to that tab of the folder in front · next and previous tab |
| `:` · `?` | Commands · every key |
| `e` · `m` · `l` | Extensions · Machines · Layout |
| `g` | Show or hide the views |
| `]` `[` | Next and previous view of the pane |
| `q` | Quit |
| `ctrl+space` again | Sends `ctrl+space` to the agent |

**Settings → Keys** can add direct chords:

- a **preset**: Orrery (the leader only, the default), VS Code (`ctrl+p` Go to, `ctrl+shift+p` Commands, ...),
  IntelliJ, or on a Mac only, **Mac** (VS Code's with `⌘` where it has `ctrl`: `⌘P`, `⇧⌘P`, `⌘1`-`⌘9`; close stays
  `ctrl+w`, the pane keys `⌃⌥` and the `alt` ones as VS Code's). A `⌘` chord works while the shell or a terminal has
  the keys, never while a view has them: the window leaves Command to the menu. Not yet tried on a Mac;
- **your own chord** for any command: **Change**, press the chord, and it is written to `[keys.bind]`; **Reset**
  goes back to the preset's.

The old ADE's git, Performance and split keys:

| Command (`[keys.bind]`) | Orrery (the leader, then) | VS Code | IntelliJ |
|---|---|---|---|
| `commit`: **Open Changes, to commit** (the dialog has no commit box: commit from the session) | `c` | `ctrl+enter` | `ctrl+k` |
| `push`: **Open Changes, to push** (push from the session) | `u` | `ctrl+shift+k` | `ctrl+shift+k` |
| `graph`: the Git graph tab | `h` | `ctrl+shift+g` | `alt+9` |
| `performance`: the processes | `r` | `ctrl+shift+u` | `ctrl+shift+u` |
| `split`: split the pane, or unsplit it | `s` | `ctrl+\` | `ctrl+\` |
| `find`: the find row over the session's terminal | `/` | `ctrl+f` | `ctrl+f` |
| `next-waiting`: the next session that needs you, around the end | `b` | `alt+n` | `alt+n` |
| `back`: what was shown before (a session's pane, a file, a view tab) | none | `alt+shift+left` | `alt+shift+left` |
| `forward`: forward again after Back | none | `alt+shift+right` | `alt+shift+right` |

`alt+shift+left` and `alt+shift+right` are `back` and `forward` in the Orrery keys too. Back and Forward walk the last 50 places
shown; a place closed since is skipped. Next session that needs you says "No session is waiting for you." when none
is.

Save is the Files pane's own: `ctrl+s` saves the shown file, `ctrl+shift+s` every open file.

A chord two commands would share, the leader's own, and the keys the window or an agent needs (`ctrl+c`, `ctrl+v`,
`ctrl+d`, `ctrl+q`, `alt+f4`, `f11`) are refused, with the reason.

The leader and a direct chord work whichever part of the window has the keys: an agent's terminal, an extension's
view or the shell, on Windows and on a Mac (the leader held down counts once; `cmd` chords stay the menu's).
`esc` closes the open layer that has the keys, the innermost first, also when a terminal kept the keys behind it
(Needs you, a view's dialog, the pane's session list, Feedback). It does nothing while a screen or a dialog is open (New session, Commands, Settings, a question): those keep
their own keys.

To leave a command's chord to the program in a terminal, turn off its **In a terminal** switch in **Settings → Keys**
(written to `[keys] terminal`, a list of commands):

```toml
[keys]
terminal = ["back", "forward"]   # while a terminal has the keys, these chords go to its program
```

Unset, it is `["close", "sidebar"]`: `ctrl+w` and `ctrl+b` reach the program (a shell's delete-word, Claude Code's
"background this command", tmux's prefix) and every other chord is taken. While a session's terminal has the keys, a listed chord reaches its program; in a Files
pane, a view's tab, a view you gave the keys, or the shell, it runs as before. `find` has no switch: its `ctrl` and a
letter already work only in a terminal (listed, the file is refused with the reason).

### Appearance

**Settings → Appearance**: Dark, Light, or System (follows your computer while Orrery runs). It applies at once, to
the window and to every view.

**Motion** (`[layout] motion`): **System** (the default) follows your computer's reduce-motion setting (Windows:
Settings › Accessibility › Visual effects › Animation effects; macOS: Accessibility › Display › Reduce motion);
**On** always moves; **Off** never does. Off, the sidebar opens and closes at once, the working mark stands still and
the logo swaps without a fade. It applies at once.

**Limits:**

- **Only the app's own motion:** what the toolkit animates by itself (a view's collapsing section, say) follows your
  computer's setting, not this one. The app's menus do not fade either way.
- **A session already working** keeps its mark turning until its state next changes.

The app draws in its own fonts, built in: Inter for the interface, JetBrains Mono for paths, counts and keys,
Space Grotesk for the wordmark. Nothing to install; their licences are in `THIRD-PARTY-FONTS.md` beside the app.

### The first start, and after an update

With no agent yet, **Welcome** lists the agent CLIs found on your computer (and where to get the others) and the
starter views by name, each with what it does. Tick the ones you want: they install as from Add-ons, with the same
question about what each may reach. While Orrery's skill has not been answered and an agent is found, Welcome also
asks it, in place of its own dialog after: **All agents found**, **Only the ones I tick** or **Not now**, the same keys
written ([Orrery's skill](#orrerys-skill-in-your-agents)). **Start an agent** applies the choice; **Skip** and the
close button are Not now. **Skip** closes it. It opens once (`[welcome] seen`).

Under the starters, **Views that need your OK** lists the shipped views that ask for `[requires]` and are not installed,
each with its title, description and what it may reach, unticked. Tick any and **Install selected** asks the same
consent as Add-ons, then installs only what you allowed; a failed one says why on its row and Continue still goes on.

Limits:

- **Shown at the first start only,** and read once when Welcome opens: a view installed elsewhere meanwhile still shows
  until Welcome closes. Later, Add-ons is where they are.
- **Nothing is offered** when the list of extensions cannot be read, or none is waiting: the section is not drawn.
- **A view also listed under Views to add** appears there alone, with its tick.
- **The skill question shows once its answer from the host arrives**: closed before that, Welcome leaves it to the
  skill's own dialog, which then follows.

After an update, **What's new** shows the releases you crossed once (`[welcome] version`). Both are in Commands.

### Orrery's skill in your agents

Agents you run in a session (Claude Code, Codex, GitHub Copilot, pi, Gemini CLI) can ask the app to do things with `orrery command`, but only if they know it exists. **Orrery's skill** tells them: a short skill and a few lines in the agent's own instructions file ([What agents can do in the app](../automate/agents-in-the-app.md)).

- **On the first start,** when an agent is found, **Install Orrery's skill** asks for whom, with two check boxes: **All agents found** (the default) or **Only the ones I tick**. **Install** writes at once, with no further question. **Not now**, `esc` or the close button installs nothing, writes `skills.install = "off"` if the key is not set yet, and Orrery never asks again. The dialog waits until no screen is open; when Welcome shows, Welcome asks instead and the dialog does not follow.
- **Settings › Skill** (group **Orrery's skill**) does it at any time: a row per agent found with its state (Not installed, Installed, Update available, Changed by you and kept, Markers damaged) and **Install**, **Update** or **Remove**, and **Install for all** on top. It runs what `orrery skills` runs, whatever you answered on the first start. An agent the computer lacks is not listed. An account of an agent has its own row (**Claude Code, Work**) while its folder is there: its buttons act on that folder only, and **Install for all** on every row.
- **The answer is a key:** `[skills] install` in `config.toml` (`"all"`, `"off"` or a list). Every desktop start installs, for what the key names, the skill that is not there yet.

Limits:

- **It writes into other tools' folders,** in your real home folder even when `ORRERY_HOME` is set: a dev build writes the real agent folders. Only the key is in `ORRERY_HOME`. Where, and what it does with a changed or damaged file: [CLI](../reference/cli.md#extensions).
- **An account gets the skill when you add it**, if the agent's usual folder has it, and never at a start: `skills.install` does not name accounts. One you write in the file by hand waits for **Install** on its row.
- **An agent installed later** is picked up at a start only when the key is `"all"`; with a list or `"off"`, use Settings › Skill.
- **With Codex installed,** pi and Gemini CLI see the skill twice, under one name: they also read Codex's folder.
- **Cursor is not supported.** `COPILOT_HOME`, `CODEX_HOME`, `CLAUDE_CONFIG_DIR`, `GEMINI_CLI_HOME` and the like are ignored: the usual folders
  are written, and those of [the accounts you added](#two-accounts-of-one-agent).

### Coming from another app

Orrery brings folders and sessions from two apps: the old **Orrery ADE** and **cmux**. When one of them is on this
computer and you have not answered yet, the first start asks, before Welcome (which follows it). Both found: one
dialog, **Coming from another app**, with the app picked above the list; import one, the other stays in Settings.

Both use one dialog, **Coming from Orrery ADE** or **Coming from cmux**: what was found, a tick on each folder and
each session (a folder's tick picks or drops all of its sessions), what each session runs, and **What stays behind**.
**Import N sessions** writes the ticked ones to your `config-ade.toml` as `[[folders]]` and `[[sessions]]`, and a
toast says how many came. **Not now** writes nothing and asks again at the next start; **Don't ask again** sets
`[migration] <app> = "skipped"` (an import sets `"imported"`). Nothing starts: the sessions come in stopped, until
you press one.

#### Settings › Migrations

One row per app: its name, its key (`[migration] old-ade`, `[migration] cmux`), what was found or why not (*Not found
on this computer*, *macOS only*, a file it cannot read and how to fix it, *Imported Dec 8 · 2 new since*) and
**Import…**, which opens the dialog on that app. Import… is off when there is nothing to read; its tooltip says why.
Commands has **Import from the old Orrery ADE…** and **Import from cmux…** too. Each import lists only what is new
since the last one, and **Don't ask again** stops only the question at start: Import… here still works.

#### From the old Orrery ADE

It reads the old ADE's `orrery.db` (in `%APPDATA%\com.kouji.orrery` on Windows,
`~/Library/Application Support/com.kouji.orrery` on macOS), read-only: nothing in the old ADE changes.

| In the old ADE | Becomes |
|---|---|
| A project | A folder of the same name. A folder with that name already is used, never made twice. |
| Each of its worktrees (an agent) | A session in that folder: its directory, its branch, its agent in **Run**. |
| The agent's conversation | The session's `session`: **Continue** picks it up. |
| An agent whose launcher is not installed | The same agent all the same (`run = "claude"`), never a shell. Its row says to install the launcher; starting it before then says the same, with where to get it. |

A second run lists only what is new: a worktree is known by its directory and its agent.

Limits:

- **What comes is projects and their worktrees only.** The old ADE's layouts and open tabs, theme and settings,
  tickets and their comments, review queues, its extensions, each agent's model, effort and task, a project's icon
  and colour, and terminal output stay behind.
- **A worktree whose directory is gone stays behind**, named with the reason, and so does an agent with no CLI
  recorded.
- **Only the usual place is read.** A database elsewhere: `orrery ade import --from <orrery.db>` brings it into
  `[[projects]]` and `[[agents]]` in `config-ade.toml`, which the app takes in only at its own first start.
- **A session needs its agent's launcher to start.** Imported without it, it stays stopped and says to install the
  launcher (Extensions) or its CLI; once installed, the same session starts with no edit.
- **With the old ADE open**, what it has not written to disk yet is not seen: close it first.
- **A folder's name decides where sessions go:** a folder of yours with the same name as an old project gets its
  sessions, even if you made it for something else.
- **You are asked once:** after you import or say no, a start does not ask again. Settings › Migrations still can.
- **Three things the old ADE had are left out:** a language server in the editor (hover, go to definition,
  references, Go to symbol), the grid of every agent in Agent mode, and the settings for auto-approve, tool trust
  and a budget cap (an agent's CLI asks and limits in its own way).
- **Three smaller ones too:** a file opened in your system's app (copy its path from the row's menu), sessions
  started again by themselves after a restart (a stopped session is one press on its row), and the line of what an
  agent is doing under its name (its CLI shows it in its tab).

#### From cmux

It reads the file cmux saves its windows to, `~/Library/Application Support/cmux/session-com.cmuxterm.app.json`,
read-only and without cmux running: nothing in cmux changes.

| In cmux | Becomes |
|---|---|
| A workspace | A folder of the same name; its group (`work /`) shows before the name. A folder with that name already gets the new sessions (*adds to your folder*). |
| A workspace's splits | *opens as a group of N panes*: its terminals open side by side, as in cmux. |
| Each terminal | A session in that folder, in its directory and branch. |
| The agent cmux recorded, and its conversation | The session's agent in **Run** and its `session`: *continues its conversation*. |
| A terminal with no agent | A shell (*shell*). One that ran an agent cmux did not record says *shell · no agent recorded*. |

Limits:

- **macOS only.** cmux runs on macOS; on Windows and Linux the row says *macOS only* and Import… is off.
- **cmux must have saved once.** Until it has written its file, the row says *Not found on this computer*.
- **Only terminals come.** Browser tabs, markdown and file previews, running programs, scrollback, workspace colours
  and pins, and cmux's own settings stay behind; the dialog lists them.
- **An agent cmux did not record comes as a shell.** cmux records an agent and its conversation only after
  `cmux hooks setup`: run it in cmux, use each agent once, then **Look again**.
- **Format version 1 only.** A file saved in a newer format is refused with *update Orrery*; nothing is imported.
- **A terminal is a session already when one has its directory and its program** (or its conversation): cmux's
  titles change with what runs, so names are not compared. After a `cd` in cmux, that terminal reads as new.
- **Sessions arrive stopped**, like every import: press one to start it.
- **A file Orrery cannot read** (its permissions) is named on the row with the fix: give your user read access to
  `~/Library/Application Support/cmux`.

### Screens

| Screen | Opens from | What it does |
|---|---|---|
| New session | **New session**, **+**, `ctrl+space t` | A shell or an agent, its folder, directory and branch. |
| Commands | `ctrl+space :` | Every command, by name. Type to filter; `enter` runs the picked row. |
| Add-ons | The top bar, `ctrl+space e` | Install, update and remove extensions, in their two groups (Workspace, Orrery agent), one or several at a time. Install shows what it may reach first; **Remove** asks first, closes its views and keeps its settings in `config.toml` unless you tick otherwise. See [Add-ons](#add-ons). |
| Machines | The top bar, `ctrl+space m` | The computers your agents run on. See [Machines](#machines). |
| Settings | The top bar | One dialog, its pages in this order: **Keys** (the leader and direct chords, and which a terminal keeps), **Appearance** (theme, motion), **Terminals** (the shells and the default one), **New session** (what it starts on: Run, model, effort, branch template, worktrees folder), **Changes** (the Changes dialog's list, tree or flat; says to install Changes while it is not), **Layout** (pane sizes), **Views** (hidden views, Files' autosave), **Updates**, **Notifications**, **Your agent** (whether it writes [lines](#lines-your-agent-writes), and with which model), **Cost** ([what those questions used](#what-orrery-asked-your-agent)), **Machines** and **About** (where your setup lives). Each row names its key in `config-ade.toml` (or `config.toml` for an extension's): writing the key by hand does the same. |

### Machines

The top bar's **Machines** (`ctrl+space m`) lists this computer and every other one your agents run on, each with how
it is reached (`local`, `ssh <address>`, `relay <the relay's name>`), its state (`● connected`, `◌ reconnecting`,
`○ offline`) and its agents. **Open** goes to one of its agents, or to New session there when it has none;
**Reconnect** tries a lost one at once.

There are two ways to reach a machine, one per machine:

| | SSH | The relay |
|---|---|---|
| Use it when | the machine's agents need not be seen anywhere else | its agents are to be seen in every Orrery Desktop you sign in. The web and the phone show Orrery's own sessions only |
| You do | **Add a machine** here, or `orrery machine add <name> <address>` | on that machine: `orrery node join <relay>`, once; here: `orrery login <relay>`, once |
| It needs | an SSH server there that takes your key | a relay you can both reach; nothing open on the machine |
| Who sees the traffic | the two computers | the relay can read it |

**Add a machine** (`a`) takes a name and the address you give `ssh` (`me@devbox.example`, or a `Host` from your SSH
config). It uses your own SSH setup and stores no password:

- **SSH fails:** you see SSH's own error and what to check. **Try again** runs it again.
- **Orrery is not there:** you see the system and the install command. It runs over SSH only after you press
  **Install and connect**.
- **Orrery answers:** the machine is written to `config-ade.toml` as `[machines.<name>] ssh = "<address>"`, and the
  app connects.

New session then has a **Machine** field while another machine is connected. An agent runs on its machine, not in the
app: a lost connection does not stop it, and the app tries again after 1, 2, 5, 10, then 30 seconds.

While a machine is away, its sessions say so: the header reads **devbox not connected** beside the name, and **Go to** says it in
place of the state. In the tabs, the sidebar and the switcher its mark is a grey bar, and the bottom strip does not count it as
running; one that needed you or had finished keeps that mark. **Reconnect** stands where Start, Continue and Stop were; in the menus those are off. The terminal
keeps its last screen. What you type there goes nowhere, and the bottom line says it.

When it is back, every session that still runs there goes on in its tab; the others show as stopped. When the machine
or its Orrery restarted meanwhile, the bottom line says which stopped: *alpha and beta stopped while devbox was away:
press Start to open them again.*

**Remove** deletes `[machines.<name>]`. A relayed machine has no Remove here: run `orrery node leave` on that machine.

**Limits:**

- **SSH keys only:** SSH runs with `BatchMode=yes`, so it never asks for a password or a passphrase. Load your key
  with `ssh-add`, and accept a new host key once with `ssh <address>` in a shell.
- **`orrery` must be on the other machine's `PATH`** for a non-interactive SSH session. An install that only adds it
  in a login profile is not found.
- **Each connection is three SSH runs**, so a slow handshake is felt three times. A lost one is tried eight times,
  then reads offline until **Reconnect**.
- **The install command is guessed** from `uname -sm`; a machine without `uname` is taken for Windows.
- **A machine joined to a relay is not added over SSH:** it is refused with the two ways out (sign in here, or
  `orrery node leave` there). One that is in both lists shows once, as relayed; its SSH entry reads `unused`, with
  the command that removes it.
- **While a machine is away** what you type is not kept for later. In a pane under 560 points wide the header drops
  the views' and extensions' buttons and the account until it is back; under 420 the tag reads **away** (hover it for the
  machine). A machine that sleeps reads as connected until its connection ends. The dot beside the machines in the bottom strip turns amber. What a stopped session had on its screen is gone. A
  session renamed from elsewhere meanwhile shows its new name at the next start of the app.
- **Remove is refused while that machine has running agents:** close their tabs first.
- **Launchers are looked for on this computer.** For another machine, New session offers every launcher, found or
  not, and you type the folder there.
- **A machine you write by hand** in `config-ade.toml` while the app runs is reached the next time it opens.
- **The relay's list is read** at start, when Machines opens and every 30 seconds while it is open. Without a
  sign-in only SSH machines are listed, with no message. A relayed machine next to you still goes through the relay.
- **Not checked across two real computers:** both ways were tested with Linux containers, not over a real network or
  to a Mac.

### Add-ons

One list: every extension in the published list and every one installed, under its group (**Workspace** works with
every agent, **Orrery agent** only with Orrery's own). The filters are **All**, **Workspace**, **Orrery agent**,
**Installed** and **Updates**; the head says what the filter shows (on **Updates**, how many have a newer version), and
while you search, how many match (`2 of 10 match "ji"`). The search reads the name, description, author, tags and kinds.
The footer says where the list came from and how old it is (`list · extensions.json · updated 2 min ago`), with
**Refresh**; on **Updates** it offers **Update all N**.

A row's acts are small icon buttons; hover one for its name: **Install** (a down arrow), **Update** (an up arrow, the
new version beside it as `↑ 1.3.0`) and **Remove** (a bin). An installed row also shows its **Loaded** switch and
`✓ installed`.

- **Select several.** Tick a row's box, or press `space` on the row under the cursor (the accent bar at its left). The
  footer becomes the batch bar: `N selected`, then **Remove N**, **Update N** and **Install N**, each counting only the
  rows it applies to (a built-in counts for none of them). `esc` clears the selection.
- **One consent for the batch.** Install or Update opens one dialog with an entry per extension: its groups and what it
  asks for (its `[requires]` when installed, else the keys the list names). Untick one to leave it out; the title and
  the button count again. A single install is the same dialog with one entry and **Allow and install**.
- **Progress.** The installs run one at a time, each with its steps (download, verify, install) as the CLI reports
  them. Close the dialog with **Hide**: it goes on, and each row shows a spinner or `waiting`. At the end it says
  `N done, M failed: <name>: <the CLI's reason>`, with **Retry**. One that went well alone says so in the status line.
- **Details.** Press a row, or `enter` on it: its state, kinds, author, runtime, source, tags, npm package, the dates the
  list gives, its folder, `orrery install <id>` and, when the list names an npm package, `orrery install npm:<package>`,
  then what it may do. Its footer has **Install** or **Update**, the **Loaded** switch and the bin to remove it. A
  built-in says it updates with Orrery. **← All** or `esc` goes back.
- **Remove.** The dialog names the folder it deletes. Its `[extensions.<id>]` table in your `config.toml` is kept, so
  installing it again picks its settings back up; tick **Also remove its configuration** to delete it too
  (`orrery remove <id> --purge-config`).

A shipped view that asks for `[requires]` does not open until it is installed. Its row here installs it with the same
consent as Welcome's **Views that need your OK**: the same question, one at a time.

**What reloads live,** in every session at once, with no restart: one reload reads the installed extensions again and
opens, loads again or closes their views and panes.

- **Install, Update, Remove** here.
- **The Loaded switch:** turned off, the extension's views and panes close; turned on, they come back.
- **Refresh**, and opening Add-ons: when what is installed changed since the views were last listed (an install made
  outside the window), they follow too.
- **The CLI:** `orrery install`, an update or `orrery remove` typed in a session asks the running app to reload. By
  hand, or from an agent: `orrery command run orrery.extensions.reload` (it answers how many are installed).

| Key | Does |
|---|---|
| `↑` `↓` | Move the cursor |
| `←` `→`, `tab`, `shift+tab` | Previous / next filter |
| `space` | Tick or untick the row |
| `i` `u` `x` `l` | Install, update, remove, load or unload the selection, or the row when nothing is ticked |
| `shift+u` | Update all |
| `enter` | The row's details |
| `esc` | Close a dialog, then the details, then clear the selection, then close Add-ons |

The keys wait while you type in the search box.

Limits:

- **One consent covers the batch,** so it is easier to say yes to more than you meant: read each entry, untick any.
- **The consent comes before the download.** An extension that is not installed shows the `[requires]` keys the list
  names (`net`, `spawn`), not their scopes; `orrery install` checks the downloaded manifest against them.
- **Steps, not bytes.** The progress shows download, verify and install only: no sizes, hashes, dependency or build
  lines, and no list of what changed between two versions' grants.
- **One at a time.** A batch of ten waits for each; a failure does not stop the others.
- **An updated view shows at once,** with no restart: it loads again in place. What it held (a scroll position, an
  open file, typed text) is lost, as when it first opens.
- **A reloaded view loses its state** (install, update, the switch turned on again): it starts as when it first opens.
- **Turned off hides its views and panes** in this app; an open pane of it closes. Its row stays, switch off.
- **Refresh sees a changed extension, not changed files:** an update in place at the same version, with the same
  manifest, shows after an Update here or the CLI's reload, not after Refresh.
- **Newer versions are checked only at start:** the **Updates** filter counts what the list said then; **Refresh**
  reads the list again.
- **Built-ins are not removed or updated here:** turn one off with its **Loaded** switch; it updates with Orrery.
- **No list** (offline, nothing cached): the screen says so and keeps the installed extensions; install from a source
  with `orrery install github:<owner>/<repo>` or a folder. A list that failed to refresh keeps its copy, says how old.
- **A shipped view with `[requires]` waits for its install:** until then its views stay closed, and the log says
  `orrery install <id>`. Welcome offers it at the first start only; here it is always listed.
- **The row's acts have no words:** their names are in the tooltip and read by a screen reader; the keys (`i`, `u`,
  `x`) do the same.
- **Removing keeps the configuration** unless ticked; ticked, only the user `config.toml` loses the table, never a
  workspace's.

## Updates

The app looks for a new version when it starts and every hour. What it does with one is
[`[updates] mode`](../reference/config-keys.md#config-adetoml) in `config-ade.toml`, also in **Settings → Updates**:

| `mode` | What happens |
|---|---|
| `notify` (default) | **Update to x.y.z** appears in the top bar. Press it to see what it brings and install it. |
| `auto` | It installs when found. |
| `off` | It looks only when you press **Check now**. |

A changed `mode` or `channel` applies at the next check, with no restart: the app reads `[updates]` again each time.

Installing closes the window, runs the installer and opens the app again. Your agents keep running through the update:
what happens to the node that holds them is [`[updates] service`](../reference/config-keys.md#config-adetoml). The
popup says how many sessions continue. `channel = "beta"` also takes the builds before a release.

The download is checked against Orrery's signing key before anything runs; a file that does not match is thrown away
and the chip says so. The check runs twice: when the download ends, and again on the saved file right before it is
installed. The version in the signed file's name must be the version offered, so an older signed installer cannot be
passed off as a newer one. Limits: a Mac update from 0.30.19 or before carries no version in its signed name and is
taken on the feed's word; a file swapped by another program of yours between the last check and the start is not seen.

### Settings › Updates

One row a setting, in this order. On every page of Settings, rest the pointer on a setting's name to read what it does.

| Row | What it shows and does |
|---|---|
| **Version** | *Up to date · checked 12m ago*, the version and channel (`v0.30.3 · STABLE`). **Check now** looks at once (it reads **Checking…** until the answer); **See what changed** opens What's new. Under the row: *The last check failed:* and why with the fix, or the update card. |
| The update card | While an update is out: *Orrery x.y.z is out*, the first line of its notes, **Install and restart** (it reads **Downloading 42%**, then **Restarting…**; a failed install shows its error on the card) and **What's new**, which opens What's new on that update. |
| **New versions** | `[updates] mode`: **Tell me** (`notify`), **Install** (`auto`), **Never** (`off`). |
| **Channel** | `[updates] channel`: **Stable** or **Beta**. |
| **Extensions** | `[updates] extensions`: **Update them** (`true`, default) updates your installed extensions at a start; **Leave them** (`false`) leaves them to Extensions. |
| **Service after an update** | `[updates] service`: **Restart it** (`restart`, default) restarts the node once its agents are idle and continues each session; **Ask me** (`ask`) never restarts by itself. |

Each choice is one switch of words: press one, or focus it and use left and right. Each press writes its key once.

### Updates and what changed

- **The check:** at start, then every hour. A check that fails is tried again after 5 minutes, then 15, then
  waits for the next hourly one. The hour is counted on the clock: a computer that slept past it checks within 5
  minutes of waking. The log (`logs/desktop.log` in the Orrery home) says each version found, each failed check with
  its fix, at start why no check runs (a copy the installer did not put there), and once, when a check is skipped
  for `mode = "off"`. Limits: a mode turned on while off is seen at the next hourly turn, not at once; press
  **Check now** to look sooner.
- **The popup** at the bottom centre of the window shows when an update is out: *Orrery x.y.z is out*, with
  **What's new** (opens What's new on that update), **Later** and **Update now**. While it installs it shows
  **Downloading Orrery x.y.z…** with the percent and a bar, then **Restarting to finish the update…**; a failed
  install says why, with **Try again**. With `mode = "auto"` it opens already downloading.
- **Files not saved hold the install back.** Once the update is downloaded, the app asks *Restart to update?* and
  names them; **Discard and restart** drops their changes and installs, **Cancel** keeps the window. The popup then says *Orrery x.y.z is ready* and which
  file to save, with **Update now** to press again. With `mode = "auto"` nothing is asked: it waits, and installs by
  itself within 5 minutes of the last save. A newer version that comes out meanwhile takes its place, once it is
  downloaded. Limits: the popup's line stays until then, or until you press; a file is
  known to be unsaved only when its view says so; what you type in the last moment before the restart is lost.
- **One install, three places:** the popup's **Update now**, What's new's and the Settings card's **Install and
  restart** run the same install, and all three and the chip show the same progress. One install runs at a time: a
  second press, or the automatic install, while one runs does nothing, so the update downloads once.
- **Between quitting and opening again** nothing shows: the installer runs in the background, then opens Orrery
  (a few seconds; longer on a slow disk). Limits: there is no progress to watch, so do not start Orrery by hand
  meanwhile; the installers of 0.30.16 and 0.30.17 showed their own progress window, and an update to one of them
  still does; the setup you download and open yourself shows its pages as before.
- **The chip** in the top bar says **Update to x.y.z** when one is out, then **Downloading 42%**, **Restarting…**, or
  **Update failed**. A press opens What's new on the update.
- **Limits of the popup:** **Later** hides it until a newer version is out or the app starts again (the chip
  stays); it never takes the keys, so `esc` stays the terminal's; it is hidden while a screen is open; the percent
  shows only when the server says the download's size; on a Mac, a file or web view under it is hidden while it shows.
- **The version badge** shows the version running; it is marked while a newer one is out.
- **What's new** (the badge, the chip, **See what changed**, the card's **What's new**, Commands, and once after an
  update) is the old ADE's What's new: *What's new in Orrery* over *Release notes*, *Update available* or *Updated*;
  the newest version and *from v… · N releases*; then each release: its tag and date, its summary, and its changes,
  features first, each behind its type (FEAT, FIX, PERF, REFACTOR, CHORE). Which releases: after an update, those
  you crossed; while one is out, those newer than yours; otherwise the newest. **Load older releases** under them lists
  the ones before, 10 at a time; the list scrolls. **View full changelog** opens the
  releases page in your browser; **Continue** closes it; while an update is out, **Install and restart** installs it.
- **Check now** in **Settings → Updates** looks at once, whatever `mode` says.

**Limits**

- It needs the network and GitHub: offline, or with GitHub down, the check fails and says why; nothing else changes.
- A build you made yourself never updates itself, but still reads the changelog.
- A copy run from a disk image or a translocated path on a Mac never updates: **Check now** says *Move Orrery to the
  Applications folder to get updates.* Windows says the installed-copy line instead.
- A feed that names a newer version with no download for this system (macOS may lag) makes **Check now** say
  *No build of x.y.z for this system yet.* instead of *up to date*.
- `mode = "off"` never looks by itself; **Check now** still does. While `config-ade.toml` cannot be read nothing is
  looked for, installed or restarted by itself, as the file may say so.
- A release can take up to an hour to show in an app left open (up to 5 minutes more after the computer sleeps);
  **Check now** or a restart sees it at once. Each check is one small request to GitHub (under 1 MB).
- With `service = "restart"`, a restarted session loses its screen and scrollback; it comes back with its agent's
  resume command, so the conversation goes on. A plain shell starts fresh in its folder, and a program left running
  in it ends. A launcher that can only continue the last conversation in a folder may pick another session's.
- With `service = "ask"` nothing restarts on its own: the older node keeps the sessions until you restart it.
- When the node restarts, every view (Changes, Files, an extension's pane) loads again against the new one: what
  it held (a picked file, a folded folder, its scroll) is lost. In the few seconds between the two nodes a view's
  call fails with *not connected*.
- The changelog lists the app's releases only: not the harness's, nor an extension's.
- What's new opens on the releases you have not seen; older ones load 10 at a time with **Load older releases**,
  from the same file read once (no search, no jump to a version). **View full changelog** needs a browser.
- A change shows no author, commit or link: the release feed the app reads does not carry them.
- Offline, What's new says *Couldn't load the changelog* and why, with **Retry**; after an update it falls back to
  the notes the updater saved.

## Notifications

The app shows a system notification when an agent stops to ask you something (**"checkout-fix needs you"**, with its
folder, or the permission it asks in its CLI's words when the CLI says so) or finishes its turn (**"checkout-fix is done"**). Pressing it brings the window forward on that agent's tab.
Set it in **Settings → Notifications**, or by hand in
[`[notifications]`](../reference/config-keys.md#config-adetoml) of `config-ade.toml`:

| Key | Values |
|---|---|
| `needs-you` | `true` (default) or `false` |
| `done` | `true` (default) or `false` |
| `when` | `"unfocused"` (default): only while another window is in front. `"always"`: also while Orrery is. `"never"`: none. |
| `sound` | `true` (default): the notification makes a sound (`cue` says which). `false`: it shows silently. |
| `cue` | `"system"` (default): the toast plays your system's notification sound. `"ping"`, `"chime"`, `"pop"`, `"glass"` or `"submarine"`: Orrery plays its own cue (the old ADE's five) and the toast is silent. |
| `volume` | `0` to `100`, default `70`: the loudness of Orrery's cue (squared, so 50 is a quarter of the power). `0` plays nothing. The system's sound keeps the system's volume. |

In Settings, **Sound** is one list: **None** writes `sound = false`; **System** and each cue write `cue` (and turn
`sound` back on when it was off). **Play** beside it plays the picked cue at the set volume; **Volume** shows while a
cue of Orrery's is picked.

- One per change, and one for each new question, at most every 10 seconds for one agent: an agent already waiting when the app opens is not announced, nor again for
  the same question.
- Changes are looked at once a second, so a notification comes up to a second after the change.
- Never for the agent you are looking at while the window has the focus.
- Three or more within 2 seconds come as one (**"3 agents need you"**); pressing that one only brings the window
  forward.
- A change in Settings counts from the next notification, without a restart.

**Limits:**

- **Windows needs the Start-menu shortcut** for a toast to show the app's name and icon. The installer makes it;
  run it again when the shortcut is gone.
- **Focus Assist (Do not disturb) hides them**, and so does turning Orrery's notifications off in Windows' settings:
  the app cannot tell.
- **A dev build shows as its AppUserModelID**, not as Orrery.
- **The focus check is Windows only:** elsewhere `"unfocused"` shows every one, as `"always"` does.
- **A press opens that session in its own folder,** opening the folder when it is closed. The notification of several
  agents at once, or of a session closed since, only brings the window forward.
- **Coalescing waits:** a notification shows up to 2 seconds after the change.
- **`cue = "system"` is the system's sound,** as its settings say (Windows: **Settings → System → Notifications**);
  **Play** does not play it. Focus Assist mutes it, but not Orrery's cue, which plays even when the toast is hidden.
- **No sound device, muted output, or a play that fails:** silence, and one line in the log (the first time a run);
  never a dialog.
- **Orrery's cues are made by Orrery,** not sound files: no cue of your own.
- **A bad value is refused with the file:** `volume = 150` or `cue = "beep"` makes `config-ade.toml` a file that
  [does not read](#when-config-adetoml-does-not-read): your last good setup applies and the footer says what to write.
  Settings refuses them before writing.
- **`sound` only matters with a notification:** `when = "never"`, or `needs-you` / `done` off, plays nothing.

## Send feedback

**Send feedback** in the bottom strip (the send arrow; the arrow alone in a narrow window or beside a footer view), **Send feedback…** in
Commands and **Settings → About** open a dialog, and Orrery sends the message itself to the Orrery team, through a
form-to-mail service (Web3Forms, with the team's key shipped in the app:
[config keys](../reference/config-keys.md#config-adetoml)). With `[feedback] url = ""` or `key = ""` nothing is
posted: the same three places open your mail app on a message to the team, with the version line filled in
(`Orrery 0.30.0 · Windows`).

1. Pick a kind: **Bug report**, **Feature request** or **Other**.
2. Write the message. **Enter** starts a new line; **Ctrl+Enter** sends. **Send** stays off, and its tooltip says
   what is missing, until both are there.
3. Your email, only if you want an answer: replies go there.
4. **Send**. Orrery sends it itself, no mail app needed; the dialog says **Sent. Thank you.** and closes, and the
   bottom strip says **✓ Feedback sent. Thank you.** for a moment. **Esc** or **Cancel** closes it without sending.

**What is sent:** the kind, the message, your email when you gave one, and the line the dialog shows:
`Orrery 0.30.0 · Windows`. Nothing else: no file, no path, no session's or folder's name, no machine's name, no log.

**When it does not go:** the dialog says what happened and keeps your text, with **Try again**, **Copy the message**
(the kind, the text and the version line, ready to paste) and **Open your mail app instead** (the same, as a mail).
Offline, it says **You are offline** with the same ways out.

`url = ""` turns the dialog off again: every Send feedback opens your mail app.

### When an agent sends feedback

An agent in a session can offer to send feedback for you with the action `orrery.feedback`
([What agents can do in the app](../automate/agents-in-the-app.md)):

```bash
orrery command run orrery.feedback --input '{"kind":"Bug report","message":"The build hangs at link."}'
```

The window asks you first, **every time**: **Send this feedback to Orrery's makers?**, with the kind and the whole
message as it would be sent (a long one scrolls). Only a press on **Send** sends it, through the same path as the
dialog. **Cancel**, **Esc**, **Enter** or a press outside say no, and the agent is told you said no. The command
prints `{ "sent": true }` once the service took it.

**Limits:**

- **Asked every time, with no "always allow".** There is no setting that skips the question.
- **Needs the open app.** With no Orrery window, the call is refused at once ("open Orrery"); with the window open but
  not ready to ask yet, it is refused saying to send it from Send feedback. Nothing is sent either way.
- **20 seconds to answer.** After that the agent is refused ("Nobody answered") and nothing is sent; a later press on
  Send says it was too late. A window hidden in the tray still asks, unseen, and times out the same way.
- **One question at a time.** A second call while one waits (or is being sent) is refused; nothing queues.
- **Off with the dialog.** `[feedback] url = ""`, or the default service with no `key`, refuses the action naming
  those keys.
- **Same checks as the dialog:** a kind of `Bug report`, `Feature request` or `Other`; a message not empty and at most
  5,000 characters, trimmed. The agent cannot give an email.
- **What is sent:** the kind, the message, Orrery's version and the system's name. Nothing else.
- **What you see is what goes:** characters that would not show (control codes, terminal escapes, direction
  overrides, zero-width marks) appear written out, as `\u{1b}`; the message itself is sent as the agent wrote it.
- **The message is never logged;** only why a send failed is.

### Error reports

The app also sends its own errors to the Orrery team, with no question asked. Every error its log writes (a crash, a failing
script of the window or of an extension's view) and every warning of Orrery's own waits in `logs/desktop.report`,
beside the log. A report goes after 30 minutes, or sooner once 16 KB wait: one message to the same service, with the
version line. Nothing went wrong: nothing is sent. The first run's Welcome shows it as a ticked **Send error reports**;
untick it there, or later in **Settings › About › Send error reports**, or write `errors = false`:

```toml
[feedback]
errors = false
```

**Limits:**

- **What is masked before a line is kept, and again before it is sent:** a password in a URL (`user:pass@`), the
  value after `token`, `password`, `secret`, `api_key` or `key`, bearer tokens, the known key shapes (`sk-`, `ghp_`,
  `github_pat_`, `glpat-`, `xox…-`, `AKIA…`, JWTs), and your home folder, written `~` (in `desktop.log` too). A secret
  in another shape is not recognised; a harmless `key: value` can be masked too.
- **Not every failure is a report.** A view's call that fails because the service is away, or is still the one
  from before an update, is a state the app already said once: it is in the log, not in a report. So is a slip of
  your own that the footer answers with its fix (pasting with nothing on the clipboard).
- **On by default, and no question is asked** before a report goes: turn it off if you do not want it. `url = ""`
  or `key = ""` stops feedback and reports both.
- **What a line can hold:** the names of folders, files, branches and extensions. Never terminal text, keys, file
  contents or prompts; tokens are masked; no email, name or machine name.
- **The same line once,** with how many times; 100 different lines and 32 KB a report, the rest only counted.
- **Not sent** (offline, refused): the lines wait and go with the next report. The waiting file stops at 256 KB.
- **After a crash or a quit,** what was waiting goes a minute after the next start.
- **Turned off,** what waits is dropped within a minute, at once from Settings or Welcome: turning reports on again
  never sends what went wrong while they were off. Nothing is kept while they are off, or while a folder's own file
  says so, though the windows of one home share the waiting file: a window with
  reports off empties it for all of them.
- **While `config-ade.toml` cannot be read** (a slip in a hand edit), nothing is sent and nothing new is kept; what waits stays: the file
  may be the one that turned reports off.
- **A folder's own file wins** over yours, as for every key: `errors = true` in a folder you trust turns reports on in
  the window opened there. Settings then shows **Sending**.
- **The service's plan is the ceiling:** Web3Forms' free plan takes 250 messages a month for one key, and blocks
  for an hour an address that posts too often. Reports are never closer than 10 minutes.
- **A library's warnings are not sent** (they are in the log file); a script's line does not say which view wrote it.
- **Only the desktop app:** `orrery` in a terminal and Orrery's service send nothing.
- A change to `errors` or `key` in the file applies within a minute.

## The log

The app writes what went wrong to `<Orrery home>/logs/desktop.log` (`~/.orrery/logs/desktop.log` by default,
beside the harness's `orrery.log`). **Open the log file** in Commands opens it in your system's app for `.log`
files; attach it to a bug report.

Each line is the time (UTC), a level, where it happened (`app`, `host`, `node`, `view:<id>:<view>`, `update`,
`panic`) and what. Every start writes the app's version, your system, the Orrery home, the folder the app started in and the
`orrery` it runs (its path, how it was found, its version, and whether another `orrery` comes first on your
`PATH`: a terminal runs that one, not the app's). Then the node: the one recorded (address, pid, version, the
folder it started in) or that none was, the command that starts one and where, and when it fails all it said and
the end of the node's own log. Then: a view that stopped, kept its last good build or was refused, and why; the link
to the node lost; a call to the node or to `orrery` that failed, with its error; a failed update check or install;
a crash; and every failure or warning the footer showed (`footer`), which keeps only its last 20 while the window is open.

Never in it: what a terminal shows, the keys you type, files' contents, prompts, environment values or extensions'
secrets. A token that shows up in an error is written as `***`.

### Trace events

For a bug a failure line does not explain, **Settings → About → Trace events** (or `[log] trace = true` in
`config-ade.toml`, [config keys](../reference/config-keys.md#config-adetoml)) writes a `TRACE` line for every event
Orrery's host sends the window and every call or post the window makes: its direction (`→`, `← call`, `← post`), its
name and its size in bytes. Payloads are never written:

```text
2026-12-07T10:04:05Z TRACE shell ← call orrery.setting 38 B
2026-12-07T10:04:05Z TRACE shell → terminal.output 4120 B
```

The switch applies at once, without a restart; the file is read at start too. Turn it off when the bug is caught.

**Limits:**

- **Payloads are never written:** names and sizes only, so what a terminal showed, what you typed and any secret
  stay out of it; it tells you what passed and how big it was, not what it said.
- **It stops by itself at 20 MB** written since it was turned on, and says so in the log; turn it on again in
  Settings. The log is set aside at the next start when over 2 MiB, so one run can leave about 22 MB.
- **It costs while on:** each event opens the file; a busy terminal makes the window slower. Off, it costs nothing
  but one check an event.
- **Events and calls only, not their answers,** and only the window's: the views' own channels are not traced.

**Limits:**

- **On this computer only:** nothing sends it anywhere. Read it before you share it: paths and session folders are
  in it.
- **2 MiB, then one old file:** at start, a log over 2 MiB becomes `desktop.log.1` (the previous one is replaced). A
  long session can grow it past 2 MiB until the next start.
- **A view that keeps failing** (a call it repeats) writes a line each time.
- **A warning from a library Orrery is built on** is written once a run, however often it repeats.
- **Deleted while the app runs**, the file starts again, with its first lines, at the next event or **Open the log file**.

## Slow checkouts on Windows

Windows Defender scans every file a new worktree or checkout writes, which can make creating one several times
slower. **Settings → About → Slow checkouts on Windows?** shows the PowerShell line that excludes the folder your
sessions' directories share (`Add-MpPreference -ExclusionPath '…'`); **Copy** puts it on the clipboard. Run it in
PowerShell opened as administrator.

**Limits:**

- **Orrery never runs it**, and never asks for administrator rights: you run the line, or not. The old ADE ran it
  itself behind Windows' administrator prompt.
- **Files in that folder are no longer scanned** while they are written. Exclude only a folder of code you trust.
- **The folder is a guess:** the one every session's directory is in. When that is a drive or your home folder, the
  line shows `C:\path\to\your\code` to edit first.
- **Windows only:** the row is not shown elsewhere. A policy set by your organisation may refuse the change.

## Options

```bash
orrery-desktop [--home <dir>] [--node <url>] [--workspace <dir>] [--token <token>]
```

| Option | Variable | What it does |
|---|---|---|
| `--home <dir>` | `ORRERY_HOME` | The Orrery home to use instead of `~/.orrery`. |
| `--node <url>` | `ORRERY_NODE` | The node to connect to. By default this machine's, started when none runs. |
| `--workspace <dir>` | `ORRERY_WORKSPACE` | The folder sessions start in. By default the current one. |
| `--token <token>` | `ORRERY_NODE_TOKEN` | The token another machine's node issued (`orrery node token`). |

`--dev <checkout>` is for working on the app itself.

## Limits

- **A folder's own `.orrery` loads only once you trust the folder.** Its `.orrery/config-ade.toml` (shells,
  sessions, tabs, `[new-session]`, `[feedback]`, `[machines.*]`, layout) and its `.orrery/extensions` can run
  commands, so a folder you cloned gets no say until `orrery trust grant <folder>`; the log says once which folder
  was skipped. Your own `~/.orrery` is always read. The background service reads the answer when it starts: after
  granting, **Restart service** (Commands) for views of that folder's extensions.
- **A shell installed while the app runs** shows in New session after the next start: shells are looked for once.
- **Three panes a tab at most**, all side by side or all stacked; a view's tab is never in a group. A Files pane
  counts as one: in a tab that has three panes already, or is a column, a file opens it in a tab of its own.
- **Unsaved files are asked about:** closing the file, the pane or the tab, **Close others**, **Close to the right**,
  quitting and installing an update ask in the app's own dialog (one question naming the files); **Discard** drops the changes, **Cancel**
  keeps every tab and the window. The Files extension cannot veto a close. Every way to quit asks: the window's ✕,
  `alt+f4`, the tray's **Quit Orrery**, `cmd+q`, a Mac's menu and Dock, Commands, the leader's `q`, a chord bound to
  `quit` and an extension that runs it. Logging off quits without asking, and so does the tray while the app starts.
  Turning an extension off, updating it from **Extensions** or removing it asks too, about that extension's unsaved text only. **Retry** after a failed update or remove does not ask again, nor does an update waiting behind another.
- **A window that hangs still quits from the tray and with `cmd+q`.** After 3 seconds with no answer the app ends; when
  files were unsaved, the system's own box asks first, with **Cancel** as its default. The ✕ of a window that hangs
  does nothing.
- **`ctrl+w` is the program's while a terminal has the keys** (a shell's and Claude Code's delete-word): it closes
  the shown file of a Files pane (then the pane) or a view's tab, and a terminal's pane closes with the leader then `w`. **Settings › Keys**, the "In a
  terminal" switch of Close pane, turns that off: `ctrl+w` then closes a terminal's pane too. Clicking into a
  view beside a session does not take the keys from its terminal.
- **"Working" is what an agent's CLI reports:** a plain shell that prints shows as running.
- **Continue needs the CLI's own flag:** no button for a shell, or for an agent whose launcher names none. Orrery's
  own agent starts fresh.
- **A stopped session keeps nothing of its screen**, and a terminal that was already running before the window
  opened gets a tab only when you press it.
- **A single press in Files waits half a second** before opening Changes, so a double press does not flash it.
- **A folder that is not a git repository is not watched by Changes**, and Files reads a busy folder at most a few
  times a second: a change there can take a moment to show; `r` reads at once.
- **After the service is replaced** (an update, **Restart service**) Files, Changes and every other view load
  again: what a view watched was held by the service before. A view's own state (a scroll, an open folder that
  was not saved) starts over. **While the older service is still there** (it waits for your agents), a view that
  needs the new one says so and how to restart it; until then it may show nothing.
- **Changes reads git again each time its dialog opens**, and **Refresh** under "No changes" reads it by hand. Both
  are there because the watch can miss a change: a commit or a stage made in a terminal inside a git worktree
  touches no file in the folder, and a very busy folder (a build) can outrun the watch. Files has its own
  **Refresh** (`r`).
- **Changes draws only the rows in view** (the TypeScript and the Rust one): 10,000 changed files open as fast as 50. What it
  gives up: a row that scrolls out loses the keyboard focus; a file picked from outside the list (handed over
  from Files, the first after a read) is scrolled to and its folders opened, and they stay open; the scroll bar can shift slightly while the taller rows (a conflict, the merge box) are first
  measured; the merge message keeps its text but not its focus when scrolled out and back. A file's diff is read
  only when the file is picked.
- **Windows and macOS only.** On Linux there is no desktop build: use the harness, `orrery`, in a terminal
  ([Install](../start/install.md)).
- **Views cost memory:** each runs in its own sandbox of up to 256 MB. Most take a few MB; a Rust view about 20 MB.
  A view that fails shows its error in its own block, and the sessions keep working.
- **A restart of the node ends the programs in its terminals.**
- **A session's tab does not show its directory:** it is in the pane's header once the session shows. Ports and a program's notifications are not shown yet.
- **Sidebar sections are an extension's views:** see [their limits](#sections-in-the-sidebar). They are hidden by the icons-only rail.
- **The compact sidebar has no drag and no rename in place:** widen it first. A window too narrow for the rail
  hides it whatever the setting says.
- **The sidebar's slide (0.2 s) is drawn over the session:** the terminal keeps its size until the rail has opened
  (and takes its new size as soon as the rail starts to close), so it is resized once. A view filling the centre
  stays over the moving rail until it settles. **Settings → Appearance → Motion** turns it off.
- **`ctrl+b` is the terminal's while a terminal has the keys:** Claude Code's "background this command", bash's
  back a character and tmux's prefix reach the program; there the sidebar folds with the top bar's button only.
  Turn the sidebar's **In a terminal** on in Settings › Keys (`[keys] terminal` without `sidebar`) to take `ctrl+b`
  everywhere; anywhere but a terminal it folds the sidebar.
- **A chord is taken from every terminal unless you leave it:** the VS Code preset's `ctrl+enter`, `ctrl+\` and the
  IntelliJ preset's `ctrl+k` no longer reach a program in a session (`ctrl+\` is a shell's quit, `ctrl+k` its kill
  line). `[keys] terminal` (Settings › Keys › In a terminal) leaves one to the terminal and keeps it everywhere
  else; `[keys.bind] <command> = ""` takes it away everywhere. The Orrery preset puts these commands on the leader only.
- **A chord left to the terminal** (`[keys] terminal`) still runs everywhere else; the leader always works, so the
  command is the leader's key there. A program that ignores the key just loses it. A view in the sidebar you click
  into, with a session shown, counts as the terminal: the chord goes to that view, which drops it.
- **Commit and push need the Changes add-on** (the TypeScript one): the key opens its dialog on the shown session
  (a second press keeps it open: the key itself never commits or pushes), and does nothing but say so when Changes
  is not installed or the session is not in a git repository. Graph and Performance need Git graph and Performance.
- **The palette lists Commit and Push as Changes' commands**, without their chord; graph, Performance and split
  are in the Keys list and Settings › Keys, not in the palette.
- **An agent typed into a shell is not seen as an agent.** Only a session made with an agent in **Run** shows the
  agent's chip, the views for agents and "needs you".
- **Views follow the session's directory as you set it**, not where you `cd` to afterwards.
- **A screen shown again is the node's copy of it:** character sets (line drawing), tab stops, hyperlinks, images,
  blink and strike-through are not in it; what the program prints next carries them again. The node keeps 2 000
  lines of scrollback a session; a session shown again gets the last 500.
- **Two clients, one size:** a session has one size, the one of the client typed in last. The other client draws
  that grid in the top left of its pane (or cut, when it is larger) until you type in it.
- **A shell does not come back with its screen** after the computer restarts: it starts again, empty, in its
  directory. Model and effort apply to the start made from the dialog only.
- **After the computer restarts, nothing starts by itself:** the bottom strip says how many agent sessions open in a
  tab were stopped, with **Continue all** (each on its last conversation when its launcher can, else fresh) and a
  ✕. It shows only when the service had to be started and nothing was running; it also shows after **Stop all and
  quit**, and not after the service was replaced by an update (that continues its own sessions). Plain shells and
  sessions with no tab are not offered.
- **The bottom strip keeps the last 20 notices:** its clock mark (with the count; red when one failed) lists them,
  newest first; picking one shows it again, and **Clear the list** empties it. A failure stays in the strip after its
  six seconds until its ✕; a newer notice shows over it for its own six seconds. The list lasts while the window is
  open; the log file keeps every failure. A long notice is cut in the strip: its tooltip and the list give it whole.
- **The directory is typed:** there is no folder picker.
- **One view shows in one pane at a time:** in a split, the second pane says the view is open beside it.
- **The bottom strip keeps 55% of its width for the status items** while a footer view shows: past that they are
  cut (the directory first), never drawn under the view. Performance cuts its frame time, then its process count.
- **Performance's dialog is 720 by 480** (smaller in a smaller window) and is a snapshot: **Refresh** or `r` reads
  again. Its bars compare each process with the heaviest one shown, not with the whole computer.
- **`[layout] left` is ignored** by the app: nothing sits left of the centre but the rail.
- **The first start imports once:** each project of the old ADE becomes a folder and each saved agent a session.
  After that the two lists are separate.
- **Stop all agents** (Commands; the top bar has no button for it) stops the sessions that run an agent, not plain
  shells.
- **The changed-lines count is for agents on this computer**, read at most every 15 seconds for each folder; a
  folder that is not a git repository shows none. The time running counts from when the node started the agent.
- **The file list for `@` is the folder's first 20 000 files** that git does not ignore; with more, type more of
  the path. An older Review's card is read-only there (edit a comment in Review).
- **Pause stops, it does not freeze:** the terminal of every session that runs an agent is closed after one
  question (plain shells are left alone, and so are sessions on a machine that is not connected: the message says
  how many). **Run all paused agents** (Commands) opens them again. The list of what was paused lasts until the
  window closes or reloads.
- **Questions come one at a time:** a second question (Stop, Delete, a close with unsaved changes) asked while one
  is open waits for it to be answered, then shows. Enter cancels a question whose button is red (Stop, Delete,
  Remove); press the button itself, or Tab to it, to go ahead.
- **Branch and New worktree are for agents on this computer.** On another machine the agent starts in the folder
  as it is. A branch other than the one checked out needs New worktree: Orrery never switches the branch of a
  folder under you.
- **Model and effort come from the launcher:** one that lists none offers neither, and Orrery's own agent takes
  neither here.
- **A renamed agent keeps its name while it runs:** the node holds it, so every open window shows it; a saved
  agent's name in `config-ade.toml` does not change. Orrery's own agent is renamed in its tab only. The menu key opens no menu on a row, since a
  row does not take the keyboard.
- **Dropping a tab on its own row does not reorder it:** use the … menu. A view named in `[layout]` that is not
  installed is kept in the file and shown greyed in Layout.
- **What's new needs the notes the updater saved before installing:** an install done by hand shows none.
- **There is no bottom Terminal:** a session is a terminal; for a shell, start one with New session (or **Shell
  in ~**). A plain terminal an older version opened is not listed and keeps running in the node until the node
  stops (`orrery node down`).
- **A tab's ✕ shows on hover only when the pointer is over the ✕ itself:** on the tabs not in view it is dimmed,
  never hidden, since the app cannot style a child on its tab's hover.
- **Picking a mode writes `config-ade.toml`;** a mode that cannot be saved is still shown and says so in the status
  bar.
- **Go to lists at most 20 000 files** of the folder, the ones git does not ignore (`rg --files`, else
  `git ls-files`); with neither installed it lists no file and says so.
- **A direct chord is taken before the agent's terminal hears it:** a chord you bind is one the agent's program no
  longer gets, nor does a view, unless `[keys] terminal` lists its command. While a screen or a dialog is open the chord is not caught: the key goes where it
  would go without it.
- **Back and Forward forget on reload:** the history lasts while the window is open. A pane moved to another tab
  is still the same place; a session deleted is skipped. A step back, then a new place, drops what was ahead.
- **A file outside every running session's folder does not open:** Files reads the folders sessions work in and
  nothing else, so its tab says the file may not be read, with Reload. Start a session in that folder, then press
  Reload.
- **A file kept from the last time takes the folder of the running session that holds the file** (the deepest
  one when several do): its path is shown from there, and its comments go to that session. While that session is
  not running, the file is refused the same way (the file may not be read) and has no Comment; it clears once the
  session runs.
- **Without the Files extension no file opens:** a Files pane saved in a tab says the extension is not installed,
  with **Open Extensions**, and opens again where it was once the extension is back. An app from before panes
  ignores the extension's pane and opens no file: update the app.
- **Screen readers:** the window's buttons, tabs and rows have names; a terminal's text is not read out, and a
  dialog's title is announced as a button.
- **Back and Forward are `alt+shift+left` and `alt+shift+right`, not VS Code's `alt+left` and `alt+right`:** the
  window takes a bound chord from every terminal, and those two move by a word in a shell and in an agent's prompt.
  `[keys.bind] back = "alt+left"` binds VS Code's anyway.
- **Next session that needs you goes by when each began to wait**, the latest first, as the bell's list does; it
  has no leader `n` (that is the next tab).
- **Escape in the `@` file list** closes the list first; a second Escape goes where Escape went before.
- **The `@` list shows eight matches**, a file's name before its folders, the shortest path first; type more of
  the path for the rest.
- **A chord names the key, not what shift types on it:** `ctrl+shift+1`, never `ctrl+shift+!`; the same on any
  keyboard layout. `ctrl+-` and `ctrl+minus` are one chord; `plus` is the keypad's `+`.
- **In the light theme a terminal keeps a program's 256 and truecolour colours:** a CLI that prints its own grey
  for a dark terminal is faint on light; the 16 colours follow the theme. The secondary text of the light theme is
  below the AA contrast for small text.
- **Terminal colours, what is not honoured:** a change of theme recolours what is printed after it, not what is
  already on the screen; faint text that is also reversed dims the background it becomes, not the text; the
  underline colour (`58`) and blink are not drawn; italic shows only when the terminal font has an italic.
- **A link in a Markdown preview opens only web and mail addresses** (`http`, `https`, `mailto`), after Files'
  consent for it; an extension that does not declare links cannot open any
  ([Views](../extend/views.md)).
- **Files shows on a session in a git repository only**, a shell or an agent; a session elsewhere opens files from
  Commands.
- **On a Mac and Linux the app takes its `PATH` from your login shell** as it starts, so `claude` and the other
  tools your terminal finds are found by the app, its background service and every session; shells start as login
  shells (`-l`), as the system's terminal starts them. Limits: the shell has 5 seconds to answer, after which the app
  keeps its own `PATH` and the log says so; a slow profile makes the app open that much later; a background
  service that was already running keeps the `PATH` it started with until it is stopped (`orrery node down`).
- **Extension views on a Mac** (Files, Changes and the others) are shown inside the window as on Windows, with one
  difference: while a popup or a menu is drawn over a part of a view, that view is hidden whole until it closes,
  where Windows hides only the covered part. On Linux the window shows sessions and terminals only, and the log
  says how many views are not shown. The tray, the leader key, the Start-menu shortcut and reloading the shell with
  `--dev` are Windows' only.
- **The title bar (Windows):** the system's caption shows for a moment as the window opens, until the shell has
  started. The resize border is the window's outer few pixels: where a view's pane reaches the window's edge, that
  edge resizes only outside the pane. A maximized window has no resize border, no shadow and square corners, as
  Windows draws any maximized window.
- **The title bar (macOS) is written and not yet run:** the hidden title bar and the traffic lights' room at the
  bar's left were never tried on a Mac.
- **A narrow window** can push the bar's right end, its three buttons with it, out of sight; widen the window, or
  use Alt+F4 and the taskbar.
- **A view is a window of its own inside the app.** While a dialog or the Needs-you list is open, the views are
  hidden so it is not drawn under them. A menu leaves them on screen: the part of a view under the menu is cut away
  while it is open. Its shadow stops at a view's edge.
- **A menu over an agent's terminal:** the terminal keeps the keyboard, so what you type walks the menu instead of
  reaching the program; nothing typed while a menu is open reaches it. No item is lit until the first arrow.
- **A view's own menus** (Files' right press, a file's sub-tab) are drawn inside its window: they stop at its edges and
  take the pointer only.
- **A menu is 180 to 320 points wide;** a longer item ends in an ellipsis and says itself whole in its tooltip.
- **One line of text is cut with an ellipsis** in a narrow pane; widen the pane to read it all.
- **The queue's "since" is this run's:** how long an agent has waited counts from when this window saw it, not from
  when it began.
- **A build you made yourself never updates itself,** whatever `mode` says: only a copy the installer put in place.
- **An update holds the installer in memory** while it is checked (tens of MB).
- **Cursor** shows "needs you" only when its CLI rings: it reports no state of its own
  ([Launchers](../extend/launchers.md#limits)).
- **A character the built-in fonts lack** (Chinese, Japanese, Korean, most emoji, some symbols) draws in a system font
  that has it, so a line mixing scripts can look uneven. The fonts carry only the weights the app uses (Inter 400 to
  700, JetBrains Mono 400 to 600): no italics. They add about 0.8 MB to the program, loaded at start.

---
title: The desktop app
section: Use
order: 6.7
---

# The desktop app

Orrery's desktop app (`orrery-desktop`) is [the ADE](ade.md) in a window drawn for a desktop: proportional type,
icons, panes you drag, menus under the pointer. It is the same ADE underneath: the same node, the same agents, the
same extensions and the same `config-ade.toml`. An agent you start here is there in `orrery --ade`, and the other
way round.

It replaces the old ADE (the `orrery-ade` app): an installed old ADE updates to it by itself.

**Not released yet.** The first release is 0.30.0. Until then it runs from a checkout:
`pnpm desktop:dev` ([manual testing](https://github.com/kouji-dev/orrery/blob/main/harness/docs/manual-testing.md)).

## Install

| System | What to run | Where it goes |
|---|---|---|
| Windows 10 and 11 | `Orrery_<version>_x64-setup.exe` from the [releases](https://github.com/kouji-dev/orrery-releases/releases/latest) | `%LOCALAPPDATA%\Programs\Orrery`, for your user, no administrator needed |
| macOS, Apple silicon | `Orrery_<version>_aarch64.dmg`: drag Orrery to Applications | `/Applications/Orrery.app` |

The installer brings `orrery` (the harness) with the app. The first start installs the agents' launchers and the
starter views, as `orrery --ade` does.

To remove it on Windows: **Settings → Apps → Orrery → Uninstall**. Your setup (`~/.orrery`) stays.

## The window

| Part | What it holds |
|---|---|
| Top bar | The mode (**Agent** or **IDE**), previous and next session, Commands, **Feedback** while review comments wait, the Needs-you bell, the theme button (dark or light), **Pause** (it becomes **Run all** once it has stopped agents), Machines, Add-ons, Settings. In IDE mode the open tabs are here. |
| Rail (left) | Your agents by project, the saved ones under them, **Spawn**. A running agent's row shows how long it has run and the lines it changed (`+256 −75`, against the last commit). A filter field finds an agent or a project by name (`/` goes to it); the row at the foot folds the agents that are not running away. In IDE mode: the running agents, then the views placed on the left (Files, Projects). |
| Centre | The agent: its terminal, or Orrery's own conversation. Above it, its state, folder and machine, and its actions. |
| Side pane (right) | The views placed on the right (Changes, Review, Search). |
| Bottom pane | The views placed below. |
| Footer and status bar | Footer views (Performance), then what runs, what needs you, the machines and the workspace. |

- **Agent mode** shows one agent, large. The side and bottom panes open from the agent's action bar.
- **IDE mode** docks the panes and puts the tabs in the top bar.
- A border between two panes drags. Released, the sizes are saved as [layout mode](ade.md) saves them
  (`[layout.size]`).

### New agent

**Spawn** (or `ctrl+space t`) asks which agent, and where:

- **Model** and **Effort**: shown only when the agent's launcher lists them ([Launchers](../extend/launchers.md#model-and-effort)). **default** (nothing picked) adds nothing: the CLI uses its own default. The footer shows the command that will run. A saved agent does not keep them: reopened, it starts with the CLI's default.
- **Project**: one of your saved projects fills the folder; **Other folder** lets you type one.
- **Branch**: the folder's branch is shown. Pick another, or **+ New branch…**.
- **In a new worktree**: the agent starts in a worktree of that branch, made beside the repository
  (`<repo>-worktrees/<branch>`). The folder is shown before you press Start.
- **First prompt** (optional): after the agent starts, Orrery asks before it types the prompt into it.

### Menus

A right press opens a menu on: an agent in the rail (go to, new agent in its folder, a terminal there, copy its
path, reveal it, stop), a saved agent (open, open as a new session, remove), a project (new agent here, copy path,
remove), a tab of the top bar (close, close others, close to the right, move), and a pane's tab (hide, reload).
**Rename** is in an agent's menu; pressing a tab's title twice does the same (`enter` keeps the name, `esc` not). The name lasts while the agent runs.

### Arranging the panes

A view lives in the left, the right or the bottom pane. To move it:

- the **…** button at the end of a pane's tabs: move the shown view to another pane, left or right among its
  tabs, hide it, or show a hidden one;
- **drag** its tab onto another pane's tab row;
- the **Layout** command (`ctrl+space l`): every view with its place, for the keyboard.

Each change is saved at once to `[layout]` in `config-ade.toml`, as the terminal's layout mode writes it.

### Orrery's own agent

Orrery's own agent is a conversation, not a terminal. Beside what the terminal shows of it:

- **Attach a file:** the paperclip, or `@` typed in the message, lists the files of the agent's folder; type to
  narrow it, `↑` `↓` move, `enter` puts `@<path>` in the message, `esc` closes the list and keeps your text.
- **open changes →** on the edited-files card opens the Changes view.
- **Review:** when the Review view holds comments for this agent, a card above the message lists them, with
  **Send review** and **Discard**.

### Needs you

The bell lists every agent that waits for you, the latest first: one that asks a permission or a question, and one
that is done. A press goes to that agent; you answer in its own tab. The dot on the bell is amber while a question
is open.

### Terminals

The bottom pane has a **Terminal** tab: plain terminals in the agent's folder, beside the views placed below. They
run your shell (PowerShell on Windows, `$SHELL` elsewhere) in the node, so they are still there when the window
opens again.

| Do | How |
|---|---|
| Show or hide the pane | `ctrl+space T`, or **Terminal** in the agent's action bar |
| A new terminal | `ctrl+space +`, or **+** in the pane |
| Split it right | `ctrl+space S`: two side by side, a border you drag between them |
| Rename | Press its tab twice; the name lasts while the terminal runs |
| Close | **✕** on its tab; it asks first while a program still runs |

### Feedback

While review comments wait to be sent, the top bar shows **Feedback** with their count, across every agent. A press
opens Review, where **Feedback** lists them and **OK** sends each agent its own
([The ADE's own extensions](ade-extensions.md#review-and-the-feedback-queue)). With nothing queued the button is not
there.

### Go to

The file button of the top bar opens **Go to**: type part of a name to jump to an agent, a saved agent, a view, a
command, a file of the agent's folder, or a project. Start with `>` for commands only, `@` for agents, `#` for
projects. `↑` `↓` move, `enter` goes, `esc` closes. `ctrl+space f` opens it too.

### Keys

Every command has a key after the leader (`ctrl+space ?` lists them). **Settings → Keys** can add direct chords:

- a **preset**: Orrery (the leader only, the default), VS Code (`ctrl+p` Go to, `ctrl+shift+p` Commands, ...) or
  IntelliJ;
- **your own chord** for any command: **Change**, press the chord, and it is written to `[keys.bind]`; **Reset**
  goes back to the preset's.

A chord two commands would share, the leader's own, and the keys the window or an agent needs (`ctrl+c`, `ctrl+v`,
`ctrl+d`, `ctrl+q`, `alt+f4`, `f11`) are refused, with the reason.

A direct chord works whichever part of the window has the keys: an agent's terminal, an extension's view or the
shell. It does nothing while a screen or a dialog is open (New agent, Commands, Settings, a question): those keep
their own keys.

### Appearance

**Settings → Appearance**: Dark, Light, or System (follows your computer while Orrery runs). It applies at once, to
the window and to every view.

### The first start, and after an update

With no agent yet, **Welcome** lists the agent CLIs found on your computer (and where to get the others) and the
starter views by name, each with what it does. Tick the ones you want: they install as from Add-ons, with the same
question about what each may reach. **Skip** goes straight to New agent. It opens once (`[welcome] seen`).

After an update, **What's new** shows that version's notes once (`[welcome] version`). Both are in Commands.

### Screens

| Screen | Opens from | What it does |
|---|---|---|
| New agent | **Spawn**, **+**, `ctrl+space t` | Pick the agent and its folder; a machine, when you have others. |
| Commands | The top bar, `ctrl+space :` | Every command, by name. Type to filter; `enter` runs the picked row. |
| Add-ons | The top bar, `ctrl+space e` | Install, update and remove extensions, in their two groups (Workspace, Orrery agent). Install shows what it may reach first; **Remove** asks first, closes its views and keeps its settings in `config.toml`. |
| Machines | The top bar | The computers your agents run on. |
| Settings | The top bar | The leader key and direct chords, the theme, pane sizes, hidden views, updates, notifications, and where your setup lives. Each row names its key in `config-ade.toml`: writing the key by hand does the same. |

## Updates

The app looks for a new version when it starts and every 6 hours. What it does with one is
[`[updates] mode`](../reference/config-keys.md#config-adetoml) in `config-ade.toml`, also in **Settings → Updates**:

| `mode` | What happens |
|---|---|
| `notify` (default) | **Update to x.y.z** appears in the top bar. Press it to install. |
| `auto` | It installs when found. |
| `off` | It never looks. |

Installing closes the window, runs the installer and opens the app again. Your agents keep running in the node the
whole time. `channel = "beta"` also takes the builds before a release.

The download is checked against Orrery's signing key before anything runs; a file that does not match is thrown away
and the chip says so.

## Notifications

The app shows a system notification when an agent stops to ask you something (**"checkout-fix needs you"**, with its
folder) or finishes its turn (**"checkout-fix is done"**). Pressing it brings the window forward on that agent's tab.
Set it in **Settings → Notifications**, or by hand in
[`[notifications]`](../reference/config-keys.md#config-adetoml) of `config-ade.toml`:

| Key | Values |
|---|---|
| `needs-you` | `true` (default) or `false` |
| `done` | `true` (default) or `false` |
| `when` | `"unfocused"` (default): only while another window is in front. `"always"`: also while Orrery is. `"never"`: none. |

- One per change: an agent already waiting when the app opens is not announced, nor again while it stays so.
- Never for the agent you are looking at while the window has the focus.
- Three or more within 2 seconds come as one (**"3 agents need you"**); pressing that one only brings the window
  forward.
- A change in Settings counts from the next notification, without a restart.

**Limits:**

- **Windows needs the Start-menu shortcut** for a toast to show the app's name and icon; the tray's **Add Orrery ADE
  to the Start menu** makes it.
- **Focus Assist (Do not disturb) hides them**, and so does turning Orrery's notifications off in Windows' settings:
  the app cannot tell.
- **A dev build shows as its AppUserModelID**, not as Orrery.
- **The focus check is Windows only:** elsewhere `"unfocused"` shows every one, as `"always"` does.
- **A press goes to the tab only among the first nine;** a later tab's only brings the window forward.
- **Coalescing waits:** a notification shows up to 2 seconds after the change.
- **No sound of Orrery's own:** the system's, as its settings say.

## Options

```bash
orrery-desktop [--home <dir>] [--node <url>] [--workspace <dir>] [--token <token>]
```

The same as [`orrery-app`](../reference/cli.md)'s. `--dev <checkout>` is for working on the app itself.

## Limits

- **Windows and macOS only.** On Linux use `orrery --ade`.
- **The changed-lines count is for agents on this computer**, read at most every 15 seconds for each folder; a
  folder that is not a git repository shows none. The time running counts from when the node started the agent.
- **The file list for `@` is the folder's first 20 000 files** that git does not ignore; with more, type more of
  the path. The review card shows what the Review view queued; it is read-only there (edit a comment in Review).
- **Pause stops, it does not freeze:** every running agent's terminal is closed after one question (the
  terminals of the dock are left alone, and so are agents on a machine that is not connected: the message says
  how many). **Run all** opens them again: a saved agent with its session, any other with its launcher's
  command in its folder, not the arguments it was started with. An agent whose command no launcher has cannot
  be opened again, and Run all names it. The list of what was paused lasts until the window closes or reloads.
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
- **Plain terminals run on this computer only**, never on another machine. A split and a tab's new name last until
  the window closes; the terminals themselves stay. `orrery --ade` in a terminal does not list them.
- **Go to lists at most 20 000 files** of the folder, the ones git does not ignore (`rg --files`, else
  `git ls-files`); with neither installed it lists no file and says so.
- **A direct chord is taken before the agent's terminal hears it:** a chord you bind is one the agent's program no
  longer gets, nor does a view. While a screen or a dialog is open the chord is not caught: the key goes where it
  would go without it.
- **Escape in the `@` file list** closes the list first; a second Escape goes where Escape went before.
- **The `@` list shows eight matches**, a file's name before its folders, the shortest path first; type more of
  the path for the rest.
- **A chord names the key, not what shift types on it:** `ctrl+shift+1`, never `ctrl+shift+!`; the same on any
  keyboard layout. `ctrl+-` and `ctrl+minus` are one chord; `plus` is the keypad's `+`.
- **In the light theme an agent's terminal keeps the colours its program draws:** a CLI that prints grey for a
  dark terminal is faint on light. The secondary text of the light theme is below the AA contrast for small text.
- **A link in a Markdown preview does not open:** a view cannot open the browser yet.
- **macOS is written and not yet run:** the window, the views inside it, the installer and the updater were built on
  Windows and have not been tried on a Mac.
- **The title bar is the system's.** The mockups draw their own; Native Shell cannot yet, without losing the
  resize borders and the shadow.
- **A view is a window of its own inside the app.** While a menu, a dialog or the Needs-you list is open, the views
  are hidden so it is not drawn under them.
- **One line of text is cut with an ellipsis** in a narrow pane; widen the pane to read it all.
- **The queue's "since" is this run's:** how long an agent has waited counts from when this window saw it, not from
  when it began.
- **A build you made yourself never updates itself,** whatever `mode` says: only a copy the installer put in place.
- **An update holds the installer in memory** while it is checked (tens of MB).
- **Cursor and GitHub Copilot** show "needs you" only when their CLI rings: they report no state of their own
  ([Launchers](../extend/launchers.md#limits)).
- **Fonts are the system's** (Segoe UI, Cascadia Mono on Windows): Inter and JetBrains Mono are not shipped yet.

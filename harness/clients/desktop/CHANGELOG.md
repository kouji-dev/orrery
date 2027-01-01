# Orrery Desktop: what changed

Each `## X.Y.Z` section is that version's release page and the text the update prompt shows. A release refuses to
build without its section (`pnpm release:desktop:local`). Write for the person updating: what they see or can do now.

## 0.30.22

- Comment on a picture, spot by spot: paste a screenshot into a session on Windows, press **Comment on it** at the bottom of the window, then press a place and write. Or open a png or jpg in **Files** and press **Comment**. Each comment has its number on the picture, and your agent gets a copy with the numbers drawn on it. Update **Files** from **Extensions**. An older version of Orrery does not show the comments of a session that has one on a picture.
- Comment on a page your agent builds: **Comment** in the web page's bar, or `ctrl+m`, then press a part of the page and write. Your agent gets the part's words, its element and where to find it. A circle stays beside the part, and **Comments** brings you back to it. For pages of this computer. Update **Browser** from **Extensions**.
- Your agent can read the page beside its session, its text, headings and fields, and begin a comment on a part of it. Passwords, card numbers and codes in fields are left out.
- Comments on a page were not tried in a real window yet, on Windows or on a Mac. Not seen: that a press with **Comment** on does not reach the page, that the box shows over the page, and that what you type in the box does not go to a page that keeps asking for the keys. Until then, do not press a **Pay** or **Delete** that is real. A zoomed page or screen, a page with a strict content policy and one that reloads itself were not tried either. If a press or a letter reaches the page, tell us with **Send feedback**.
- Two accounts of Claude Code, Codex or pi at the same time: add one in **New session**, and each session says which it uses. Orrery never reads the sign-in. GitHub Copilot and Gemini CLI too, each added account with a key of its own: you say which command prints it or which variable holds it, and Orrery asks for it at each start and never keeps it. Before going back to an older version: it does not start a session on an added account.
- Agents answer your comments in their threads, and say when they are done. You see the lines before and now, and only you resolve. A number, **your turn** and a line at the bottom of the window say where an answer waits. Update **Review**, **Changes** and **Files** from **Extensions**.
- A comment whose agent stopped without an answer says so, and counts as your turn. **Send to…** in a comment asks another agent of the same folder: you read the whole message first, and its answer comes back in the same place.
- A session on a machine that is away says **not connected** in its header and in **Go to**, with **Reconnect** in place of Start and Stop. Its mark is a grey bar, and the count of what runs leaves it out. What you type there is no longer lost without a word.
- **Review**, **Git graph** and **Pull requests** follow the folder again: they stopped seeing new changes until **Refresh**, once anything else in the app had changed.
- The icons of `README`, `CHANGELOG`, `.log`, `.diff`, settings and document files have no black square behind them.
- Round corners are round over a view: comments, menus, the session list, the update box, the **Changes** dialog and the panes. A dark or square corner showed there. Not on a Mac yet.
- Fewer words on screen: the lines that told you how to use a button or what a page is for are gone, in **Changes**, **Review**, **Files**, **Search** and the empty and stopped panes too. In **Settings**, rest the pointer on a setting's name to read what it does.
- **Files** opens files of any size: whole up to 20 MB, one part at a time over that, read only over 2 MB. A file with a great many changed lines no longer freezes it.
- **Changes** opens files over 1 MB: up to 4 MB whole, and over that the changed lines with 3 around each. A new file over 4 MB has **Open in Files**. Update **Changes** and **Files** from **Extensions**.
- The diff in **Changes** and **Review** stays where you are reading while your agent changes files; before, it could jump to the top. Update both from **Extensions**.
- **Changes** and **Review**: rows no longer show blank when the list changes while you scroll. Update both from **Extensions**.
- A comment in **Review** on a change further down a file names the right line; before, it could name another one. One you wrote before the update keeps the line it had: check it before you send it.
- **Delete** with **Also remove its worktree** removes the worktree again; before, it stopped the session, then failed.
- Delete first says what goes with the worktree, such as an ignored `.env`. The worktree stays, and Delete says why, when it holds files not committed, another session, a repository of its own or a link to a folder outside. A branch with commits that are not merged stays too.
- On Windows, a worktree a program still uses is left whole, and the bottom of the window names the file in use.
- A running node is found after the computer's clock is corrected, and `orrery node down` no longer forgets it. Restart a node started by an older version once.
- Orrery's skill, installed by an earlier version and not edited, shows **Update available** instead of **Changed by you**.
- With two terminals side by side, marking text in one or right-clicking it brings your keys there. Before, the frame moved and what you typed next went to the other one.
- Drag over text in a session whose program reads the mouse, such as Claude Code, and `ctrl+c` copies all of it. Before, the selection ended after about one letter.
- Your unsaved text is kept: **Files** and the language servers' Editor have it back after you switch dark or light, and after an extension updates. Update them from **Extensions**.
- Every save in **Files** reads the disk first. If your agent changed the file meanwhile, it asks, also for a hidden tab and for Save all. Keep mine and Restore put the version on disk in Local history before they replace it.
- The folder tree in **Files** shows its git marks at once in a large repository; before, they could take half a minute or never come. Update **Files** from **Extensions**.
- A short diff fills its pane, with the sideways scroll bar at the bottom and the line numbers on the same background as the code. Update **Changes**, **Review** and **Files**.
- A paste of many megabytes into a session goes through on a slow computer too; before, it could be dropped.
- One file opens in one tab, however its path is written.
- The copies in **Local history** stay out of git by themselves. **Enter** answers the question before a restore.
- The language servers' **Editor** opens; before, it stopped on an error in the desktop app.
- Every way to quit asks about unsaved files: the tray, `cmd+Q` and the menu on a Mac, an extension. An update waits until they are saved; an automatic one then installs within 5 minutes. A window that does not answer can be quit from the tray.
- **Changes** sends what you delete or discard to the Recycle Bin or the Trash first, and asks again before it does it for good. Only the file you chose is touched, also with names like `[id].tsx`, and a repository or folder inside your project is never deleted. Update **Changes** from **Extensions**.
- Comments stay. What you write beside a line in Changes, Files or Review, or on a ticket in Backlog, is kept with its session until you resolve it, sent or not. **Comments** in the top bar lists every session's; the button in a session's header lists that session's. Update **Changes**, **Files**, **Review** and **Backlog** from **Extensions** to have it in each of them.
- Send shows the whole message for one session and types it after your press. The comments then read **sent** and stay, to answer, resolve or open again.
- What Review still held is in the same list, under **Moved from Review**. Before going back to an older version: it does not show these comments, and what was moved is not in its Review any more.
- What an extension keeps between two starts (a draft, a queue) is no longer lost when its file is damaged or two windows save at once: the damaged file is set aside and you are told.
- When a machine you reach over SSH or the relay restarts, its sessions show as stopped and **Start** opens them again; before, they read as running with nothing behind them.
- A tab of **Review**, **Backlog** or another view shows its page again after a restart; before, it was empty until you opened it a second time.
- **Changes** names its session, folder and branch when the session is stopped, and the views beside a stopped session stay on it.
- A file, a view's tab and a dialog stay on the session they were opened on. Before, with sessions on two machines, a save went to the machine of the tab in front. When that session or its machine is gone, the save is refused and says what to do.
- Deleting a session deletes its comments, and asks first when some were never sent. **Undo** brings both back.
- **Allow** and **Deny** in Needs you show for commands, file edits and web fetches. Plans, questions and other prompts are answered in the conversation: press the row to open it. A machine whose Orrery is older shows no buttons until it is updated.
- The sidebar has groups: **Pinned** first, then **Apps**, the folders extensions fill, then **Others**. Drag a folder into **Pinned** to pin it. With nothing pinned and no app, the list looks as before.
- **Describe it with your agent** is in the menu of a folder and of a session. The first press asks you, and says what is sent, to whom and when.
- Pin a folder: right-click it and press **Pin**. Its row goes under **Pinned** in the sidebar, its tab stays open and first in the top bar, with a pin where the ✕ was, and it is not closed or deleted until you press **Unpin**. **Commands** has **Pin or unpin the folder in front**, and you can give it a key.
- Before going back to an older version: it can close or delete a pinned folder, and it refuses `config-ade.toml` if you bound a key to `pin-folder`.
- Each folder in the sidebar can say what it is: right-click it, **Description…**. Then every row has two lines; a folder you did not describe shows the folder its sessions share. Without a description the list looks as before.
- A session says what it is for in its pane's header, its tab's tooltip and Go to: the description you write (right-click its tab, **Description…**), or the title its agent gives it. In Needs you a finished session shows it too.
- The header of a session that waits shows its question, after **Asks:**, not only that there is one.
- Stop and Delete end everything still running under the session's program, such as a dev server your agent started, so its port is free again. Programs that detached themselves, or that have a window of their own, are named at the bottom of the window with **End them**. A console window your agent opened (`start powershell`) ends with the session.
- To keep a server after its session, leave the program with `exit` instead of pressing **Stop**.
- A CSV or TSV file opens as rows and columns: install **Tables** from **Extensions**. **Table** and **Text**, over the file, switch it with one press, and Orrery remembers it for every file of that kind. To edit, press **Text**.
- Any extension can show a kind of file this way: once it is installed, its details say what it **opens**. One that comes with a repository waits for your press.
- Agents and extensions can list, open, show and rename your sessions: `orrery command list` shows `orrery.session.list`, `open`, `focus` and `rename`. A rename says who did it at the bottom of the window, with Undo for 8 seconds.
- Agents and extensions can create and remove sessions: `orrery.session.create` and `orrery.session.remove`. A new session starts behind the tab in front; the bottom of the window says who made it, with **Open** and **Undo**. Its first prompt is sent with no press only where the same agent already runs in that folder and has worked; else you press **Send**. **Undo** stops a prompt not yet sent.
- You are asked when it gets to be many (more than 5 new sessions in 10 minutes or 20 in a day, 3 deletes in 10 minutes or 20 in a day), and before a caller deletes a running session or one with a worktree. A yes to such a question counts from half a second after it shows.
- No agent and no extension starts an agent that a repository's own extension declares.
- An extension can have a folder of its own: its page fills the window, with no session around it, and its row has its icon. If you have **Browser**, version 0.2.0 brings its folder, pinned. For one more page, press the folder button in the bar of a web page beside a session. To be rid of the only one, right-click it: **Turn off Browser** turns off its pages beside your sessions too, with Undo.
- Agents and extensions can make such a folder, never a pinned one: `browser.open-page` takes `place`. The bottom of the window says who made it, with **Open** and **Undo**. Only you pin, close or delete it.
- Your agent can write the description of a folder and of a session, for those you did not write yourself. It is off. **Settings**, **Your agent** says what is sent, to which company and what pays before you say yes. Only Claude Code can today, and Anthropic's terms for this are not settled: read them first.
- **Settings**, **Cost** shows what those questions used: tokens, an estimated price and each question, by day, week, month or year. Your own sessions are not in it.
- Before going back to an older version: 0.30.21 shows an extension's folder as an ordinary one with the page in a tab, and asks your agent nothing.
- A pane's header shows the agent, and the model and effort it was started with.
- `focus` never takes you away from what you type: after a key in the last 5 seconds, a line offers **Show** instead.
- A running session renamed in its tab keeps running under the new name. It showed as stopped.
- Each session has an `id` in `config-ade.toml`, written once by the app. Before going back to an older version, remove the `id` lines of `[[sessions]]`: it does not start a session that has one.
- Enter says no to a question that shows over a terminal, as it does everywhere else. It did nothing there before.
- An extension's pane without items comes back after a restart without the empty bar over its page.
- The keys `1` to `9` count the tabs of the folder in front, as they stand in the strip. They counted those of every folder.
- A session opened from a folder that shows no tab comes to the front when it is in another folder. It started and stayed out of sight.

## 0.30.21

- A session that asks for a permission stays in Needs you until you answer. It left the list when another tool or a sub-agent of the same agent finished.
- A notification comes for each new question, also when the last one still waits, at most every 10 seconds for one agent.
- Esc and a failed reply end "working" for Claude Code. A failed reply needs you.
- pi, and other agents that report their own status, show working, needs you and done.
- Moving through a prompt with the arrows no longer counts as an answer.
- Selecting text in a terminal copies it when you let go, and says "Copied". Esc clears the selection. Turn it off in Settings, Terminals, Copy on select.
- New session has a New folder button beside the Folder field, and the choose-folder button is the height of the field.
- The agent tag between a pane's switcher and its path is gone.
- An extension you install, update or remove shows in the open sessions at once, with no restart.
- Orrery looks for an update every hour, not only when it starts.
- Orrery Desktop always opens: when its setup file does not read, it starts from your last good setup and says so.
- Text pasted into or sent to an agent never presses keys and never answers its questions.
- Orrery's own agent opens in the folder you pick, and Stop really ends it.
- Turning error reports off really stops them.

## 0.30.20

- A view's button on a pane shows its state: a count, a turning ring while it reads, or a mark when the read failed. Changes uses it, so you see when it is reading git.
- Changes has a Refresh button in its header, with the `r` key.
- Deleting a file in Files moves it to the system trash. Deleting a session can be undone from the footer for a few seconds.
- A hand edit to `config-ade.toml` is taken while the app is open: keys, layout, theme and mode change without a restart.
- Orrery asks before it quits while sessions are running.
- A Mac key preset, and a "Send error reports" tick on the Welcome screen.
- An agent can send feedback for you with `orrery command run orrery.feedback`. Orrery shows the whole message and asks you each time; nothing is sent without your Send.
- Installing or updating an extension accepts what its views ask for. Views that gained a permission in an update no longer stop working.
- Fewer false error reports: a file that does not exist yet (an empty Backlog) is no longer reported as an error.
- A broken `config-ade.toml` no longer lets feedback fall back to the default service: the dialog says which line to fix.
- Search, Backlog, Review and Worktrees offer their actions to agents. Row menus open from the keyboard.
- One look for every view: the same focus ring, sizes, empty and loading states across Files, Changes, Review and the rest.
- For extension authors: an `icon` on a pane's view, a `count` on a tab, a notice with one action, `desk.self.status` for the pane's button, a Markdown image helper, `orrery ext check`, and `[pack] exclude`. `@getorrery/app` is on npm.
- Files and Changes keep noticing changes after an update. Before, once Orrery replaced its service they stopped seeing new and edited files until the app was restarted.
- Changes reads git again every time you open it, and "No changes" has a Refresh button.
- Files and Changes no longer miss changes made while a build writes many files.
- While the service from before an update is still running, a view that needs the new one says so and how to restart it, instead of a raw error.
- Fewer false error reports: pasting with an empty clipboard, and a view's call made while the service restarts, are no longer sent.

## 0.30.19

- Not published: its changes are in 0.30.20.

## 0.30.18

- On Windows, an update installs in the background: the installer's window no longer shows between the app closing and opening again.

## 0.30.17

- Agents can use the app: inside a session, `orrery command list`, `show` and `run` list and run the app's actions. Files, Changes and the web pane offer 44 of them: open a file, stage and commit, open a page and more.
- On first start Orrery offers to install its skill into your agent CLIs, so an agent knows these commands. Settings › Skill installs or removes it later.
- Dragging in Claude Code and other programs that read the mouse selects text, without Shift. Ctrl+C or a right click copies it; Alt and drag gives the drag to the program.
- The caret and coloured backgrounds stay on their text on long lines. They no longer drift to the right.
- Pressing a notification opens its session in its folder, even when the folder is closed or two sessions share a name.
- A pane can hold an extension's view. The web pane is now the Browser extension.
- Extensions can add items to the app's menus and sections to the sidebar.
- The Projects panel and the Cost view are removed.
- Fixed: the Changes dialog on a scaled screen, the update popup's buttons, folder tabs' width, closing the last folder, duplicate sessions, and the Markdown outline's keys and filter.

## 0.30.16

- After an update, Orrery restarts its service by itself and opens your sessions again, each agent with its resume command. Settings › Updates can make it ask first.
- A web pane opens a file or a folder from your disk: type a path or a file:// address in its bar.
- Files and Changes show an icon for each file by its type: TypeScript, Rust, Java, Python, JSON, Markdown and many more.
- Changes lists the files inside a new folder, instead of showing the folder as one file.
- New session: picking a branch other than the one checked out always creates the session in a new worktree. It no longer refuses with "turn In a new worktree on".
- Send feedback sends your message from its dialog; your mail app is still offered when it cannot go.
- Orrery sends its own errors to the Orrery team after 30 minutes, with the version and your system, never terminal text, keys or file contents. Settings › About › Send error reports turns it off.
- On Windows, an update shows its progress window between the app closing and opening again.

## 0.30.15

- When an update is out, a popup at the bottom of the window offers What's new, Later and Update now, then shows the download in percent and Restarting. The top bar, What's new and Settings show the same progress.
- On a Mac, ctrl+space and the shortcuts work while you type in a terminal or a view.
- Esc closes Needs you, the Changes dialog, a pane's session list and Feedback even when a terminal has the keys, and cancels a tab drag.
- A web page no longer stays lit or takes the pointer under a dialog, a screen or a menu.
- Dialogs, the command palette, Go to, menus, tooltips and the find row share one look.
- The loading screen always shows for a moment at start.
- Selecting text with Shift held in a terminal is no longer cut short.

## 0.30.14

- New session lists a repository's branches in two groups, Local and Origin. An Origin branch you do not have yet is added as a new worktree under its own name.
- While New session checks which agent CLIs are installed, each agent card shows a turning ring; then it shows whether that agent is installed.
- On a Mac, a terminal takes the keyboard back when you press or let go of Shift while the pointer is over it.

## 0.30.13

- The top bar's tabs are now your open folders, and a strip under it holds the session tabs of the folder in front. A press on a folder tab shows only that folder's sessions.
- The sidebar lists folders only. A press on a folder opens its tab; the list at the start of the strip opens a session that has no tab.
- Every session is in a folder: one that had none is now in a folder named home. This is done once, when you update.
- The app reopens as you left it: the same folder tabs, the same folder in front, and the tab each folder last showed.
- `Ctrl+Alt+PageDown` and `Ctrl+Alt+PageUp` go to the next and the previous folder.
- A session's state (running, needs you, stopped) is shown on its tab, and its actions are in the tab's menu.
- New session picks the folder in front; there is no "No folder" choice any more.
- A terminal beside a web page takes the keyboard back when you click it.
- Windows gets the web page beside a session and views on stopped sessions, released for the Mac in 0.30.12.

## 0.30.12

- A web page beside a session: the globe on a session's header opens a browser pane right of it, with Back, Forward, Reload, an address, History and Open in your browser. It moves, groups and is saved like any pane.
- In a web pane, `Ctrl+L` selects the address, `Ctrl+R` reloads, `Ctrl+H` opens History, and `Alt+Left` and `Alt+Right` go back and forward.
- Files, Changes and the other views work on a stopped session too: they follow the session's folder whether its agent runs or not.
- This version is for the Mac only; Windows gets these changes with the next one.

## 0.30.11

- On a Mac, Files, Changes and the other extension views are shown inside the window, as on Windows.
- While a popup or a menu is drawn over a view on a Mac, that view is hidden until it closes.
- This version is for the Mac only; Windows gets these changes with the next one.

## 0.30.10

- After an update, the background service an earlier version started is replaced at the next start when no session runs in it, so fixes reach your sessions without a command.
- On a Mac the folder and file buttons of a path field open the system's dialog.
- Every failure or warning the footer shows is also written to the log file.
- This version is for the Mac only; Windows gets these changes with the next one.

## 0.30.9

- On a Mac, `claude` and the other tools your terminal finds are found by Orrery too: the app takes its `PATH` from your login shell as it starts, for New session, the background service and every session.
- Shell sessions on a Mac start as login shells, as Terminal does, so Homebrew and nvm lines in your profile work.
- After updating, stop the background service once so it picks the new `PATH` up: `/Applications/Orrery.app/Contents/MacOS/orrery node down`, then open Orrery.
- This version is for the Mac only; Windows gets these changes with the next one.

## 0.30.8

- On a Mac, Orrery no longer stays on "Waiting for the views to load": the start finishes and your sessions open.
- Quit, the views list and the rest of the window's housekeeping now run the same way on Windows, Mac and Linux.
- On a Mac and Linux the window shows sessions and terminals; extension views such as Files and Changes are not shown there yet, and the log says so.
- This version is for the Mac only; Windows gets these changes with the next one.

## 0.30.7

- On a Mac, Orrery starts when opened from the Finder: its background service now starts in the Orrery home, not in a folder it cannot write to.
- Quit works on the start screen on a Mac.
- When the background service refuses to start, the screen shows its own reason.
- The start checks Orrery's own `orrery` first: when it is missing or too old, the screen says so and **Download** opens getorrery.dev.
- The log says more at every start: which `orrery` the app runs, its version, another one on your `PATH`, the service found or started, and all a failed start said.
- This version is for the Mac only; Windows gets these changes with the next one.

## 0.30.6

- Claude Code and the other agents are found again when an older Claude Code extension is installed: New session lists them, and imported agent sessions start.
- A background service left running by an older Orrery no longer breaks the start. With nothing running in it the app replaces it; otherwise it asks first, with Restart.
- When Orrery cannot start its background service, the start screen says why in the service's own words.
- On a Mac the caret stays on the text as you type in a terminal.
- Importing from cmux a second time no longer adds the same sessions again.
- No console window flashes while Orrery looks for your agents' programs on Windows.

## 0.30.5

- Coming from cmux: on a Mac, Orrery reads cmux's saved session and offers to bring it over. Each workspace becomes a folder and each terminal a session; an agent keeps its conversation, and a split of two or three panes opens as one tab.
- Settings › Migrations is a new page: one row for the old Orrery app and one for cmux, each with Import… to bring over what is new at any time. It replaces the row that was in About.
- The import dialog lists every folder and session with a tick, so you choose what comes, and says what stays behind: browser tabs, previews, split sizes, scrollback and running processes.
- `orrery ade import --source cmux` does the same from a terminal; `--check` shows what would come without changing anything.
- cmux is macOS only: on Windows and Linux its row says so. Imported sessions arrive stopped, and panes open at even sizes.

## 0.30.4

- What's new is back as a dialog: press the version beside the logo, or the update button, to read what changed in every release since yours, then install from there. Load older releases to read further back.
- Settings › Updates shows your version and has Check now. When a new version is out, a card offers Install and restart and What's new; a check that failed says why.
- A failed update check tries again after 5, then 15 minutes, instead of waiting 6 hours.
- Extensions: the screen shows what each extension is and does, with details, and installing shows its progress step by step. Install several at once, and remove one from its own dialog.
- Every field that holds a path has a button that opens the Windows folder or file picker (New session, Settings).
- Settings has one page per subject, and two- and three-way choices are segmented controls.
- The Go to button left the top bar; Go to still opens with its key or from Commands.

## 0.30.3

- Ctrl+C copies the selected text in a terminal, and still interrupts the program when nothing is selected.
- Ctrl+V pastes, so text pastes into Claude Code and Codex. A right click copies the selection, or pastes.
- Text that Claude Code copies (its own copy command) lands on your clipboard.
- Alt with a letter reaches the program (Alt+B and Alt+F move by a word in a shell).
- Ctrl+_ and Ctrl+/ undo in Claude Code and shells; F1 to F12 (but F11) and Insert work in terminal programs.
- Agents pick the light or dark theme to match the app, and know when their session has the keys.
- Dropping a file on Claude Code works while it reads the mouse.

## 0.30.2

- Your Claude, Codex and other agent sessions come back as agents when you move from the old Orrery app, not as plain shells. The import offers itself at first start, and Settings › About runs it again.
- Installing extensions works again: the agent launchers, Projects and Performance now come with the app.
- The window's close button closes the window.
- Typing in an agent no longer repeats characters or garbles text when you go back and edit.
- Shift, Ctrl or Alt + Enter adds a new line in Claude and other agents. Ctrl + arrows, Home, End and Ctrl + Backspace work as in a terminal.
- The terminal caret sits on its cell and blinks.
- The Files view scrolls long folders.
- The app's icon shows when you pin it to the taskbar.
- The start screen says "Running the daemon service…" while it waits.

## 0.30.1

The new Orrery desktop app replaces the old Orrery app (0.29). It updates in place and keeps your setup.

- Sessions: each is a terminal that runs your shell or an agent (Claude Code, Codex and others). Put them in folders, open them in tabs and side-by-side panes. They keep running when the window is closed.
- Needs you: the bell lists every agent waiting for you, and you can answer a permission request from there.
- Agent and IDE modes, Go to, Commands (Ctrl+Space), Settings, and a Machines list for sessions on other computers.
- Notification sound and volume, a light and a dark theme, and the fonts ship with the app.
- Send feedback from the bottom bar, by your mail app.
- Each view (Files, Changes, Git graph and others) is its own extension: add or update it from the Extensions panel.
- Staging a file in Changes is instant again.
- The site's Desktop page shows the new app.

## 0.29.1

- One updater on Windows and macOS: the app closes, the update window downloads and installs the new version, then reopens the app.

## 0.29.0

- Terminals, memory use, git, pull requests and safety: the fixes from the November review.


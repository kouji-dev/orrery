# Orrery harness: what changed

Each `## X.Y.Z` section is that version's release page. A harness release refuses to start without its section. Write for the
person updating: what they see, can do, or must change now. The desktop app has its own: `clients/desktop/CHANGELOG.md`.

## 0.6.0

**Breaking**

- The Ink client is retired. `orrery client new --from ink` is refused, and an installed Ink client gets no more fixes. Start
  from the terminal client instead (`orrery client new --from ratatui`), or write a view for Orrery Desktop.

**New**

- Orrery Desktop: every agent CLI you use in one window, with views from extensions. It uses this harness for its sessions.
- `orrery machine`: the other computers Orrery Desktop reaches over SSH.
- `orrery command`: list, show and run what the desktop app and its extensions offer, from a session's terminal.
- `orrery skills install`: Orrery's own skill for the agent CLIs on this computer.
- `orrery ade import`: bring the setup of the old desktop app over.
- Extensions can ship launchers (an agent CLI the desktop app can start) and views in TypeScript or Rust.

**For extension authors**

- `orrery-view` is a new crate: views written in Rust.
- `orrery ext check` checks an extension before you publish it.

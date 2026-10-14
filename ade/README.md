# Orrery ADE

## Dev

`pnpm dev` (repo root or `ade/`) runs the ADE isolated from the installed Orrery:

- builds the harness from this checkout (`cargo build -p orrery-cli`, shared target) and sets `ORRERY_HARNESS_BIN` to it;
- sets `ORRERY_HARNESS_HOME` to `<repo>/.dev/orrery-home` (gitignored): the node it starts, its `node.json`, config and sessions live there, not in your real `~/.orrery`;
- runs as `Orrery Dev` with identifier `com.kouji.orrery.dev` (`src-tauri/tauri.dev.conf.json`), so app data is separate.

`pnpm start` is plain `ng serve`. Release builds are unchanged (`Orrery.exe`, `com.kouji.orrery`).

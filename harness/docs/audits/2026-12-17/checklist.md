# Audit 2026-12-17: checklist

Three read-only audits (performance, security, architecture) of the tree at `beeb8eea`. Every finding came from
reading code; none was reproduced. An item is ticked only when a spec proves the fix (the spec is named on the line).

Marks: `[ ]` open · `[x]` fixed, spec passes · `[~]` partly fixed (what is left is said) · `[d]` waits for a decision.

## Security

- [x] **S1** high · Workspace `.orrery/extensions` loaded with no trust check, by the app and the node. `clients/app/src/extensions.rs:31`, `orrery-node/src/cmd/node.rs:1288`
  - `an_untrusted_workspace_extensions_are_never_read` (node), `an_untrusted_workspace_adds_no_extension_folder` (app).
- [x] **S2** high · A view's grants are read from the live `orrery.toml` at every call: a view that can write can grant itself more. `orrery-node/src/cmd/node.rs:1301`, `orrery-policy/src/view.rs:267`
  - Fixed: a view never writes Orrery's own folders (`~/.orrery`, any `.orrery/extensions`), so it cannot rewrite an installed `orrery.toml`: `a_view_never_writes_orrerys_folders`.
  - Withdrawn (2026-12-18): the cap to `[extensions.<id>] granted` (proposed decision 0193) refused first-party views after an update; decision 0194 makes installing the approval, so a view's grants are its installed `[requires]`: `a_view_gets_what_its_installed_manifest_asks_for` (node). Left by choice: a linked `ext dev` folder a view may write can grow its own `[requires]` (the author's own folder).
  - 2026-12-17, UX wave 3: not a rules flip. The ask ("asks for more" · Allow and reload · Keep the last version) is drawn only by the terminal's `BlockFrame` (`app/ui/chrome.tsx`); the desktop draws views as panes and has no such state, so with `reask_grown_requires` on in `pass.rs` `WINDOW` a grown view would wait with nothing to answer. Needs a desktop pane state for `consent` (a mockup first), then flip `WINDOW.reask_grown_requires` and use `views::tick`'s consent path for the window.
- [x] **S3** high · Any view can open a file with the OS default verb, which runs executables. `clients/app/src/fsops.rs:169`
  - `a_view_cannot_open_a_program_only_reveal_it`.
- [x] **S4** high · Workspace `.orrery/config-ade.toml` loaded with no trust check (shells, sessions, feedback url). `orrery-config/src/ade.rs:1503`
  - `an_untrusted_workspace_layer_is_skipped_until_trusted`.
- [x] **S5** med · An opened HTML file gets its whole parent folder served, with listings. `clients/desktop/src/local_web.rs:57`
  - `a_file_opened_alone_lists_nothing_and_nothing_hidden_is_served`. Limit: a page still reads non-hidden files under its folder.
- [d] **S6** med · Extensions and the harness install are checked by a hash from the same host; nothing is signed. `orrery-registry/src/github.rs:586`, `landing/install.*`
  - signing the hash list changes the release and blocks installs until releases are signed.
- [d] **S7** med · Mac builds from third-party CI are signed on the owner's PC unseen; Codemagic holds the key. `scripts/release/mac-build.mjs:216`
  - an owner process choice; Bitrise and CircleCI hold no key.
- [x] **S8** med · Error reports: the mask misses URL userinfo, common key prefixes and the home path. `clients/desktop/src/feedback.rs:254`, `clients/app/src/log.rs:347` · Done: one `log::mask` (userinfo, `sk-`/`ghp_`/`gho_`/`ghs_`/`github_pat_`/`glpat-`/`xox?-`, `AKIA`/`ASIA`, bearer, JWT, home → `~`) used by the log and `feedback::report_form`, specs in `log.rs`; Welcome's **Send error reports** tick and Settings › About write `[feedback] errors`; docs in `use/desktop.md` and `reference/config-keys.md`. Left: the Welcome board (mockup) shows no tick yet.
  - `credentials_of_every_known_shape_and_the_home_folder_are_masked`, `a_report_masks_its_lines_again_before_it_is_sent`. Left: opt-in (decision 0182).
- [x] **S9** med · View read/write/list/watch paths are checked as text, then follow symlinks. `orrery-transport/src/view.rs:227`
  - `a_path_that_leaves_the_workspace_on_disk_is_refused`.
- [x] **S10** med · A `spawn = ["git"]` grant allows any arguments; `cwd` is unchecked. `orrery-policy/src/view.rs:288`
  - `git_flags_that_run_programs_are_refused`, `exec_cwd_must_be_inside_a_workspace`.
- [d] **S11** med · A loopback TCP peer needs no token. `orrery-transport/src/auth.rs:99`
  - decisions 0044 §3 and 0045 say a loopback peer needs no token.
- [x] **S12** low · The node's Windows pipe: predictable name, first-instance and DACL not confirmed. `orrery-node/src/cmd/node.rs:217`
  - `the_pipe_descriptor_is_owner_only`, `a_pipe_is_trusted_only_when_served_by_this_user`: a client refuses a pipe another account serves. Left: the renderer and extension-host pipes do not check yet.
- [x] **S13** low · `view.fetch` to localhost reaches the node's own `/events`. `orrery-transport/src/view.rs:305`
  - `a_fetch_to_the_nodes_own_port_is_refused`.
- [x] **S14** low · Update version comes from the unsigned feed; the cached setup is run again unverified. `clients/desktop/src/update.rs:578`
  - `an_old_signed_setup_offered_as_a_newer_version_is_refused`, `a_saved_setup_changed_after_its_download_is_refused_before_it_runs`; the Mac archive carries its version from 0.30.20.
- [x] **S15** low · Third-party GitHub actions pinned by tag; inputs interpolated into `run:`. `.github/workflows/*`
  - every `uses:` is a commit SHA: `scripts/release/workflows.test.mjs`. An action update is now a SHA change by hand.
- [d] **S16** low · Any view can start a saved agent, add a project, overwrite the clipboard, unasked. `clients/app/ui/wiring.ts:349`
  - asking on every call interrupts Files, Pull requests, Git graph and Backlog; needs a manifest grant.
- [d] **S17** low · The shipped form key lets anyone write to the team inbox. `orrery-config/src/ade.rs:925`
  - accept, or proxy the reports.
- [x] **S18** hardening · `create_private` / `restrict` do nothing on Windows. `orrery-platform/src/windows.rs:519`
  - `a_private_file_is_owner_only`.
- [x] **S19** hardening · The installer deletes `extensions` in any chosen folder. `clients/desktop/packaging/windows/installer.nsi:154`
  - `scripts/release/installer.test.mjs` reads the script: every delete of `extensions` is inside the marker check.
- [x] **S20** hardening · No cap on `view.watch` per connection. `orrery-transport/src/view.rs:342`
  - `watches_are_capped_per_extension_per_connection`.

## Performance

- [x] **P1** high · Every session start probes every launcher. `clients/desktop/ui/lifecycle.ts:42`, `clients/app/src/extensions.rs:426`
  - `a_start_probes_its_launcher_alone_and_a_found_one_is_remembered`.
- [x] **P2** high · Hidden views run git and `gh` on every folder change. `extensions/views/worktrees`, `pull-requests`, `git-graph`
  - `every_view_is_told_whether_it_is_shown_and_a_minimized_window_shows_none`, "following the folder" in the three views.
- [x] **P3** high · The file watch has no ignore list and no batching. `orrery-transport/src/view.rs:350`, `extensions/views/files/views/tree.tsx:181`
  - `a_watch_ignores_build_output_and_batches_its_changes`, `treewatch.test.ts`.
- [x] **P4** med · Session and tab calls on the UI thread; config parsed 3–4 times; PATH scanned per call. `clients/app/src/sessions.rs:33`
  - `a_refused_call_writes_nothing_not_even_the_mending_and_shells_are_looked_for_once`.
- [x] **P5** med · Opening a pane rescans every manifest and recompiles TSX on the UI thread. `clients/app/src/pass.rs:443`
  - `a_view_folder_is_compiled_once_until_a_file_in_it_changes`, `opening_a_pane_reads_no_manifest_and_closing_it_forgets_its_copy`.
- [x] **P6** med · Hidden terminals: every chunk scanned 14 times. `clients/app/ui/terminal.tsx:185`
  - `sgr.test.ts` "a chunk with none of the sequences is not scanned for them".
- [x] **P7** med · `manifest_of` and `settings()` read the disk on every call (same as A10). `clients/app/src/host.rs:1227`
  - `the_installed_extensions_are_read_once_until_they_are_refreshed`.
- [x] **P8** med · Any status flip posts the whole focus to every view. `clients/app/ui/panels.tsx:710`
  - `changed.test.ts`.
- [x] **P9** med · A closed view's watches are never released. `clients/app/src/pass.rs:276`
  - `a_closed_views_watches_are_dropped_and_handed_back_to_stop_in_their_node`.
- [x] **P10** low · The window loop works every 50 ms when idle or minimized. `clients/app/src/window.rs:1027`
  - `a_hidden_window_waits_longer_and_the_shortcut_is_looked_at_once_a_minute`, `a_pass_with_nothing_laid_out_copies_nothing_and_sees_each_write`.
- [x] **P11** low · Rust views compiled from scratch on every load. `clients/app/src/wasm_views.rs:496`
  - `a_view_is_compiled_once_per_file_and_again_when_it_is_rebuilt`.
- [x] **P12** low · Performance view refreshes every process every 2 s, hidden too. `orrery-node/src/processes.rs:21`
  - `a_tree_read_measures_only_the_roots_and_their_descendants`, `a_hidden_view_skips_its_ticks_and_ticks_once_when_shown_again`.
- [x] **P13** low · Each start spawns two CLI probes before connecting. `clients/app/src/node.rs:392` · Done: `reach` connects first and asks `harness_fits` only when the node is not reached or not this app's (`ask_harness`, spec `the_harness_is_asked_only_when_the_node_is_not_reached_or_not_kept`); a start to its own node spawns none. Nothing a person sees changed.
  - `the_harness_is_asked_only_when_the_node_is_not_reached_or_not_kept`. Left: the 3.2 s boot screen minimum (a UX choice).
- [x] **P14** low · `terms` and `props` entries outlive their terminal or pane. `clients/app/src/host.rs:359`
  - `a_late_terminal_frame_passes_and_makes_no_entry`.
- [x] **P15** low · Spinner timers run while the window is hidden. `clients/desktop/ui/rail.tsx:265`
  - `raildata.test.ts` "one ticker for the rail's and the strip's marks".
- [x] **P16** low · Container mode walks the extensions tree every 3 s. `orrery-node/src/cmd/node_sessions.rs:1532`
  - `an_install_wakes_the_extension_watch`, `a_missing_folder_falls_back_to_the_poll`.
- [x] **P17** low · The node reads the extension's manifest on every view call. `orrery-node/src/cmd/node.rs:1281`
  - `a_manifest_is_parsed_once_until_it_changes`.

## Architecture and patterns

- [x] **A1** high · One poisoning mutex over ~35 unrelated fields. `clients/app/src/host.rs:50`
  - `a_panic_holding_the_shared_state_leaves_it_usable`; every lock of the two crates is `parking_lot`; the view registry has its own lock (order: `Shared`, then `ViewRegistry`).
- [x] **A2** high · The desktop never loads manifest actions before a view declares them. `clients/app/src/pass.rs:135`
  - `a_manifests_action_is_known_to_the_desktop_before_any_view_loads`.
- [x] **A3** high · Two copies of the view list and rescan. `clients/app/src/pass.rs:135`, `views.rs:98`
  - `both_clients_rescan_through_one_fn_each_with_its_own_rules`: one `views::View<A>`, one rescan, each client its own `Rules`.
- [x] **A4** high · JSON-surface file feeds stay on a node that was replaced. `clients/app/src/surfaces.rs:124`
  - `a_file_feed_watches_again_once_its_node_is_gone`.
- [x] **A5** med · Error kinds travel as English text matched by prefix. `clients/app/src/host.rs:1293`, `watches.rs:111`, `node.rs:332`
  - `a_call_error_is_read_by_its_kind_not_its_words`, `a_reworded_message_does_not_change_the_kind`. Left: `Reply` is still a string at three boundaries (`shortcut:` marked).
- [d] **A6** med · The shell hard-codes the `changes`, `files` and browser extension ids. `clients/desktop/ui/arrange.ts:92`
  - a manifest `role` field needs a decision.
- [x] **A7** med · The shipped Changes view lives under `examples/` and has a Rust twin. `extensions/examples/changes`, `changes-rs`
  - Changes moved to `extensions/views/changes`, `changes-rs` deleted; `local-views.test.mjs`.
- [x] **A8** med · Rust views get another state shape; magic command names defined twice. `clients/app/src/wasm_views.rs:822`
  - `a_rust_views_state_is_the_jsx_views_read_as_the_sdk_reads_it`; the reserved names are `orrery_view::reserved`.
- [x] **A9** med · Three consent and policy checks live in the client. `clients/app/src/host.rs:1302`
  - `the_host_asks_policy_for_links_tabs_and_runs`.
- [x] **A10** med · No cached list of installed extensions (same as P7). `clients/app/src/host.rs:1227`
  - same as P7.
- [x] **A11** med · The app parses human CLI output though `--json` exists. `clients/app/src/node.rs:475`
  - `node_status_json_says_the_sessions_at_risk`, `install_progress_is_a_json_line_with_its_own_total`. An older `orrery` shows no install progress in the app.
- [x] **A12** med · Commands, props, kv, asks outlive their view. `clients/app/src/host.rs:94`
  - `a_closed_views_registrations_go_with_it_and_its_calls_wait_for_a_new_one`.
- [x] **A13** med · The same Mac build script in three CI files. `bitrise.yml`, `.circleci/config.yml`, `codemagic.yaml`
  - `mac-build.test.mjs` "every hosted Mac runs scripts/release/mac-ci.sh once".
- [x] **A14** low · `gh` helpers copy-pasted across four release scripts. `scripts/release/*`
  - `scripts/release/gh.mjs`; the release script specs pass.
- [x] **A15** low · Test bodies inside production modules. `clients/desktop/ui/arrange.ts:117` and six more
  - the bodies are named cases in the ten `*.test.ts` files.
- [x] **A16** low · The display string "this computer" is the machine id on the wire. `clients/app/src/machines.rs:32`
  - `machine.test.ts`, `the_local_id_is_pinned`: the id has one definition per language and one label fn; the value is unchanged. Left for a decision: views get `this computer` in `desk.sessions[].machine` but `local` in `Agent.machine`.
- [x] **A17** low · `node_sessions.rs` is 6,400 lines. `orrery-node/src/cmd/node_sessions.rs`
  - pure move into `repo.rs`, `containers.rs`, `session_config.rs`; the same 37 tests pass.
- [x] **A18** low · Duplicated heavy dependencies. `Cargo.lock`
  - notify 8, sysinfo 0.38 and wit-bindgen 0.53 remove windows-sys 0.48, the windows-core 0.57 family, wit-parser and wasmparser 0.244 (specs: orrery-runner `watch`, orrery-app `watches`, orrery-transport `views`). toml 0.9 was tried and reverted: it parses a document differently and the trust file stopped loading. The rest (thiserror 1, hashbrown, getrandom, bitflags, syn, windows-sys 0.59/0.61) comes from third-party crates only.
- [x] **A19** low · Same as S14.
  - same as S14.
- [x] **A20** low · `harness/clients/README.md` describes folders that are gone.
  - rewritten from the folder.
- [d] **D1** · Delete the empty `azeaze` at the repo root.
  - listed in the repository's local exclude file: someone keeps it on purpose.
- [x] **D2** · Delete `harness/clients/ade/`.
  - deleted; dead links left in `docs/plans/05-ade.md`, `docs/release-readiness.md`, `cloud/web/design-audit.md`.

## Limits

- Timings in the audit are estimates: nothing was measured.
- Not read by any audit: relay, Cloud, `deploy/`, the session store, OAuth token storage, the SDK, the ratatui
  client, `landing/`, the docs build, Native Shell itself.

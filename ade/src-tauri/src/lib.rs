use crate::agents::service::AgentService;
use crate::git::service::GitService;
use crate::projects::service::ProjectService;
use crate::tickets::service::TicketService;

mod agents;
mod appicon;
pub mod cli;
mod core;
mod cost;
mod defender;
mod extensions;
mod fs;
mod git;
mod cloud;
mod harness;
mod history;
mod hooks;
mod libsrc;
mod lsp;
mod metrics;
mod perf;
mod projects;
mod tickets;
mod runtime;
mod search;
mod settings;
mod symbols;
mod tray;
mod update;
mod watch;
mod workspace;

use core::database::Database;
use runtime::jobobj::JobGuard;
use runtime::RuntimeService;
use tauri::{Manager, RunEvent, WindowEvent};

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        .setup(|app| {
            // System-tray icon ("Hide to tray"). Best-effort: without it the hide
            // command refuses rather than stranding a hidden window.
            if let Err(e) = tray::init(app.handle()) {
                log::warn!("tray icon unavailable: {e}");
            }
            // Open at 80% of the CURRENT monitor (clamped to a sane floor), then
            // re-center — the config ships a fixed 1600×800 that overflows small
            // laptops and looks tiny on large displays. Runtime, because 80% needs
            // the live screen size; a failed monitor query leaves the config size.
            if let Some(win) = app.get_webview_window("main") {
                if let Ok(Some(monitor)) = win.current_monitor() {
                    let screen = monitor.size(); // physical px
                    let w = ((screen.width as f64 * 0.8).round() as u32).max(1000);
                    let h = ((screen.height as f64 * 0.8).round() as u32).max(600);
                    let _ = win.set_size(tauri::PhysicalSize::new(w, h));
                    let _ = win.center();
                }
            }
            // A7.7: record our WebView2 browser-process pid. WebView2 shares one
            // browser family per user-data-dir, so with a second Orrery instance
            // running our UI processes parent under THAT instance — the process
            // tree attaches this family to our root explicitly instead of
            // trusting the ppid walk.
            let webview_family = metrics::WebviewFamily::default();
            app.manage(webview_family.clone());
            #[cfg(windows)]
            if let Some(win) = app.get_webview_window("main") {
                let fam = webview_family.clone();
                let _ = win.with_webview(move |pv| unsafe {
                    let controller = pv.controller();
                    if let Ok(core) = controller.CoreWebView2() {
                        let mut pid = 0u32;
                        if core.BrowserProcessId(&mut pid).is_ok() && pid != 0 {
                            fam.0.lock().unwrap().push(pid);
                        }
                    }
                });
            }
            // Install the OS process-tree kill mechanism FIRST so every process
            // we later spawn (agents + their subtrees) inherits it. On Windows
            // this is a kill-on-close Job Object; the guard must live for the
            // whole process lifetime, so we hand it to Tauri managed state and
            // never drop it early. Best-effort: failures are logged, not fatal.
            app.manage(JobGuard::install());
            let pool = Database::get(app);
            let git = GitService::new();
            // projects table is created first so agents can reference it later
            let project_service = ProjectService::new(pool.clone(), git.clone());
            // settings live in the same DB; the agent service consults them at
            // spawn time (branch template + worktree root)
            let settings_service = settings::SettingsService::new(pool.clone());
            // `harness.bin` is read by free functions (the node, the providers).
            if let Ok(s) = settings_service.get() {
                harness::install::apply_settings(&s);
            }
            // Tool detection reuses the last run's successful `--version` probes,
            // so the first Settings open after a cold start costs a directory
            // sweep and no process spawns. Resolution is never cached — only the
            // probe result — so a PATH edit still lands on the next pass.
            agents::adapters::probe_cache::attach(settings_service.clone());
            // Extension host: grammar/server packs under app-data/extensions.
            // Managed before every consumer (symbols, lsp): startup() promotes
            // pending versions and prunes tmp/ + stale dirs BEFORE any dylib
            // is mapped, and loads the enabled grammars.
            {
                let ext_root = app
                    .path()
                    .app_data_dir()
                    .expect("no app data dir")
                    .join("extensions");
                let ext = extensions::ExtensionService::new(
                    pool.clone(),
                    settings_service.clone(),
                    ext_root,
                    app.package_info().version.to_string(),
                    Box::new(extensions::registry::HttpFetcher),
                );
                ext.startup();
                app.manage(ext.clone());
                // Tree-sitter symbol index (M2): per-root in-memory maps fed
                // by below-normal-priority indexer threads, content-hashed
                // blob cache in its own `symbols.db` (never the app DB mutex).
                let symbols_db = app
                    .path()
                    .app_data_dir()
                    .expect("no app data dir")
                    .join("symbols.db");
                let symbols_app = app.handle().clone();
                let symbols_service = symbols::SymbolService::new(
                    std::sync::Arc::new(ext.clone()),
                    &symbols_db,
                    Some(Box::new(move |status| {
                        let _ = core::emit::emit_tracked(&symbols_app, symbols::EV_INDEX, status);
                    })),
                );
                let symbols_store = symbols_service.store();
                app.manage(symbols_service);
                // Language-server host (M3): one process per (server pack,
                // project), started on the first navigation request, reaped
                // when idle. `lsp-workspaces/<hash>` is each project's
                // `${workspaceStorage}` (jdtls' -data dir).
                let lsp_workspaces = app
                    .path()
                    .app_data_dir()
                    .expect("no app data dir")
                    .join("lsp-workspaces");
                let lsp_app = app.handle().clone();
                app.manage(lsp::LspService::new(
                    ext.clone(),
                    settings_service.clone(),
                    lsp_workspaces,
                    Some(Box::new(move |status| {
                        let _ = core::emit::emit_tracked(&lsp_app, lsp::EV_STATUS, status);
                    })),
                ));
                // Library sources (M4): JDK src.zip + per project its
                // `Cargo.lock` crates / `pom.xml` jars → `lib_decls` in the
                // same symbols.db and read-only `orrery-lib://` documents.
                // Jobs start on demand (`libsrc_ensure`, `symbols_index_start`,
                // project registration, a lockfile change), never here.
                let libsrc_app = app.handle().clone();
                let libsrc_service = libsrc::LibSrcService::new(
                    symbols_store,
                    std::sync::Arc::new(ext),
                    libsrc::discover::DiscoverEnv::from_process(),
                    std::sync::Arc::new(project_service.clone()),
                    Some(Box::new(move |status| {
                        let _ = core::emit::emit_tracked(&libsrc_app, libsrc::EV_STATUS, status);
                    })),
                );
                libsrc_service.startup();
                app.manage(libsrc_service);
            }
            // Workspace layout/scroll document — same DB, frontend-owned schema.
            app.manage(workspace::WorkspaceService::new(pool.clone()));
            let worktree_root = app
                .path()
                .app_data_dir()
                .expect("no app data dir")
                .join("worktrees");
            let ticket_service = TicketService::new(pool.clone());
            let agent_service =
                AgentService::new(pool, git, worktree_root, settings_service.clone());
            // A hard delete renames the worktree aside and purges it in the
            // background; a crash mid-purge leaves a `*.trash-*` sibling behind.
            agent_service.sweep_trash();
            // Snapshot in-flight agents BEFORE reconciling: reset_running flips
            // them to idle, and the auto-resume flow (agents_interrupted, a
            // one-shot drain) needs to know who was interrupted by the restart.
            let interrupted = agent_service.running_ids().unwrap_or_default();
            // reconcile stale state from a previous run (crash/force-quit): no PTY
            // process survives a restart, so any in-flight agent drops to idle.
            let _ = agent_service.reset_running();
            app.manage(crate::agents::service::InterruptedAgents::new(interrupted));
            // A0.7 Phase 1: wire the emit-telemetry funnel — telemetry dir,
            // the persisted raw-trace toggle, and a notifier that (a) tells the
            // UI on `telemetry://trace` and (b) persists an auto-disable back
            // into settings so the toggle never lies after a restart.
            {
                let telemetry_dir = app
                    .path()
                    .app_data_dir()
                    .expect("no app data dir")
                    .join("telemetry");
                let raw_on = settings_service
                    .get()
                    .map(|s| s.telemetry_raw_trace)
                    .unwrap_or(false);
                let notify_app = app.handle().clone();
                let notify_settings = settings_service.clone();
                core::emit::init(
                    telemetry_dir,
                    raw_on,
                    Box::new(move |active, reason| {
                        // Auto-disable (cap hit) → write the toggle off in the DB.
                        // User-driven changes already persisted via settings_set.
                        if !active && reason != "user" {
                            if let Ok(mut s) = notify_settings.get() {
                                if s.telemetry_raw_trace {
                                    s.telemetry_raw_trace = false;
                                    let _ = notify_settings.set(&s);
                                }
                            }
                        }
                        let _ = core::emit::emit_tracked(
                            &notify_app,
                            "telemetry://trace",
                            &serde_json::json!({ "active": active, "reason": reason }),
                        );
                    }),
                );
            }
            // Windows: make sure the worktree root is excluded from Defender's
            // real-time scanning (one UAC prompt when it is not yet; see defender.rs).
            defender::ensure_on_startup(
                agent_service.clone(),
                settings_service.clone(),
                app.package_info().version.to_string(),
            );
            app.manage(settings_service);
            app.manage(project_service);
            app.manage(ticket_service);
            app.manage(agent_service);
            app.manage(crate::watch::WatchService::new());
            app.manage(crate::search::SearchService::new());
            app.manage(crate::history::HistoryService::new(
                app.path().app_data_dir().expect("no app data dir"),
            ));
            app.manage(RuntimeService::new());
            // loopback bridge for native agent hooks (permission round-trip + status)
            match hooks::HookBridge::start(app.handle().clone()) {
                Ok(bridge) => {
                    app.manage(bridge);
                }
                Err(e) => log::error!("hook bridge failed to start: {e}"),
            }
            // Install orrery's status/needs-input hooks GLOBALLY (merged into the
            // user's real config). Harmless for non-orrery runs — the hook only
            // brokers when the ORRERY_* env is present. Best-effort: never abort
            // startup if this fails.
            match (app.path().home_dir(), crate::hooks::hook_binary()) {
                (Ok(home), Some(hook_bin)) => {
                    crate::agents::adapters::install_global_hooks(&home, &hook_bin);
                }
                (Err(e), _) => log::warn!("global hook install skipped: no home dir: {e}"),
                (_, None) => log::warn!("global hook install skipped: no hook binary"),
            }

            // Metrics push loop: sample the app + every running agent's process
            // subtree (cpu%/mem) every 3s and emit `system://metrics`. sysinfo
            // derives per-process cpu% from the delta between two refreshes, so we
            // warm up with one refresh before the loop, then refresh+emit each tick.
            // Sampler + last snapshot live in shared managed state so the one-shot
            // `system_metrics` command reuses the warm sampler / fresh snapshot
            // instead of paying a cold double-sweep + sleep per call.
            let shared_sampler = metrics::SharedSampler::new();
            app.manage(shared_sampler.clone());
            let metrics_app = app.handle().clone();
            std::thread::spawn(move || {
                use tauri::Manager;
                let app_pid = std::process::id();
                shared_sampler.warm_up(); // first sample's cpu% would otherwise be 0
                let mut tick: u32 = 0;
                loop {
                    std::thread::sleep(std::time::Duration::from_secs(5));
                    tick = tick.wrapping_add(1);
                    // Why adaptive: even the scoped refresh costs real syscalls,
                    // and resource gauges are the LEAST important computation in
                    // the app — they must never compete with agents or the UI.
                    // 5s while agents run, every 4th tick (20s) when idle; back
                    // to 5s within one tick of an agent starting.
                    let active = metrics_app
                        .try_state::<RuntimeService>()
                        .is_some_and(|rt| rt.any_running())
                        || metrics_app
                            .try_state::<lsp::LspService>()
                            .is_some_and(|l| l.any_running());
                    if !active && !tick.is_multiple_of(4) {
                        continue;
                    }
                    // timed so the recurring sweep shows in the perf table —
                    // its cost is otherwise invisible (only the one-shot
                    // command path was measured) and it's a steady-state
                    // baseline-CPU suspect.
                    crate::perf::timed("system_metrics_push", || {
                        let (Some(runtime), Some(agents)) = (
                            metrics_app.try_state::<RuntimeService>(),
                            metrics_app.try_state::<AgentService>(),
                        ) else {
                            return; // services not ready yet (shouldn't happen post-setup)
                        };
                        let pids = runtime.pids();
                        let labels = metrics::commands::agent_labels(&agents);
                        // language servers ride along as `lsp:<extId>` rows so
                        // their RSS lands in both system://metrics and lsp://status
                        let lsp = metrics_app.try_state::<lsp::LspService>();
                        let lsp_rows = lsp.as_ref().map(|l| l.pids()).unwrap_or_default();
                        let m = shared_sampler.refresh_and_sample_with(app_pid, &pids, &labels, &lsp_rows);
                        let _ = crate::core::emit::emit_tracked(&metrics_app, "system://metrics", &m);
                        if let Some(lsp) = lsp {
                            if !lsp_rows.is_empty() {
                                lsp.record_metrics(&m.procs);
                                lsp.emit_status();
                            }
                        }
                    });
                }
            });

            // Perf exec-aggregate push loop (perf://stats every 2s; see src/perf).
            perf::spawn_push_loop(app.handle().clone());
            perf::spawn_ui_probe(app.handle().clone()); // UI-thread queue-delay gauge (ui_thread_lag row)

            // Cost push loop: shell out to `ccusage` and emit the global total on
            // `system://cost`. `available:false` is emitted when ccusage can't run
            // — the UI hides the readout. This loop is the ONLY thing that runs
            // ccusage: the one-shot `system_cost` command just peeks the shared
            // CostCache (A1.8 — no second node process, no thread parked behind
            // the loop's in-flight startup run).
            // The cache stays managed even with the kill switch off — the
            // registered `system_cost` command takes State<CostCache> and an
            // unmanaged state would panic the invoke; cold peek returns None.
            let cost_cache = cost::CostCache::new();
            app.manage(cost_cache.clone());
            let cost_app = app.handle().clone();
            if cost::COST_FEATURES_ENABLED {
            std::thread::spawn(move || {
                loop {
                    // timed: measured ~2.2s per cycle (npx resolution + node +
                    // full transcript scan). At the old 60s period that was
                    // ~3.7% of a core forever — a daily cost total does not
                    // need minute freshness, so 5 minutes. First emit is still
                    // immediate (loop body runs before the first sleep) — and
                    // deduped against the startup one-shot via the cache.
                    let snap = crate::perf::timed("system_cost_push", || {
                        cost_cache.get(cost::COST_FRESH)
                    });
                    let _ = crate::core::emit::emit_tracked(&cost_app, "system://cost", &snap);
                    std::thread::sleep(std::time::Duration::from_secs(300));
                }
            });
            } else {
                let _ = cost_app; // loop consumer — unused while the switch is off
            }

            Ok(())
        })
        .plugin(tauri_plugin_opener::init())
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_notification::init())
        .plugin(tauri_plugin_updater::Builder::new().build())
        .plugin(tauri_plugin_process::init())
        .plugin(core::logger::plugin())
        .invoke_handler(tauri::generate_handler![
            harness::harness_node_ensure,
            harness::harness_node_status,
            harness::harness_control,
            harness::harness_events,
            harness::harness_events_close,
            harness::harness_session_new,
            harness::harness_file_diff,
            harness::providers::harness_providers,
            harness::providers::harness_provider_set,
            harness::install::harness_version_check,
            harness::install::harness_install,
            harness::install::harness_install_cancel,
            cloud::cloud_status,
            cloud::cloud_login_start,
            cloud::cloud_login_poll,
            cloud::cloud_logout,
            cloud::cloud_machines,
            cloud::cloud_machine_has_provider,
            cloud::cloud_sessions,
            cloud::cloud_session_log,
            cloud::cloud_session_handoff,
            cloud::cloud_session_handoff_status,
            cloud::cloud_me,
            cloud::os_user_name,
            cloud::cloud_relay_ticket,
            cloud::cloud_join_this_computer,
            cloud::cloud_events,
            cloud::cloud_events_close,
            cloud::cloud_session_continue,
            projects::commands::project_list,
            projects::commands::project_create,
            projects::commands::project_update,
            projects::commands::project_init_git,
            projects::commands::project_remove,
            projects::commands::project_detect_git,
            projects::commands::project_commits,
            projects::commands::project_tree,
            projects::commands::project_dir,
            tickets::commands::ticket_list,
            tickets::commands::ticket_create,
            tickets::commands::ticket_update,
            tickets::commands::ticket_remove,
            tickets::commands::ticket_set_status,
            tickets::commands::comment_list,
            tickets::commands::comment_add,
            agents::commands::agent_list,
            agents::commands::agent_spawn,
            agents::commands::agent_update,
            agents::commands::agent_remove,
            agents::commands::agent_tree,
            agents::commands::agent_dir,
            agents::commands::agent_changes,
            agents::commands::agent_change_totals,
            agents::commands::agent_commits,
            agents::commands::agent_commit,
            agents::commands::agent_discard,
            agents::commands::agent_push,
            agents::commands::agent_action,
            agents::commands::agent_diff,
            agents::commands::agent_watch,
            agents::commands::agent_start,
            agents::commands::agent_stop,
            agents::commands::agent_input,
            agents::commands::agent_allow,
            agents::commands::agent_deny,
            agents::commands::agent_decide,
            agents::commands::agent_resize,
            agents::commands::runtime_subscribe,
            agents::commands::runtime_snapshot,
            agents::commands::agents_interrupted,
            agents::commands::shell_start,
            agents::commands::shell_stop,
            agents::commands::detect_tools,
            agents::commands::verify_tool_path,
            agents::commands::list_tool_models,
            agents::commands::agent_commit_diff,
            agents::commands::agent_commit_file_diff,
            agents::commands::agent_range_files,
            agents::commands::agent_range_file_diff,
            agents::commands::agent_commits_files,
            agents::commands::agent_commits_file_diff,
            agents::commands::agent_blame,
            agents::commands::agent_working_blame,
            agents::commands::agent_file_history,
            agents::commands::agent_merge,
            agents::commands::agent_conflicts,
            agents::commands::agent_conflict_resolve,
            agents::commands::agent_merge_abort,
            agents::commands::agent_merge_continue,
            agents::commands::agent_session_state,
            agents::fs_commands::file_write,
            agents::fs_commands::file_create,
            agents::fs_commands::dir_create,
            agents::fs_commands::file_rename,
            agents::fs_commands::file_delete,
            agents::fs_commands::file_read_binary,
            agents::fs_commands::file_open_external,
            agents::fs_commands::file_reveal,
            git::branches::project_branches_detail,
            git::branches::project_remotes,
            git::branches::project_fetch,
            git::branches::project_pull,
            git::branches::agent_pull,
            git::branches::project_branch_create,
            git::branches::project_branch_rename,
            git::branches::project_branch_delete,
            git::branches::project_branch_upstream,
            git::branches::agent_checkout,
            git::branches::project_branch_update,
            git::hunks::agent_file_hunks,
            git::hunks::agent_hunk_revert,
            history::commands::history_list,
            history::commands::history_file,
            history::commands::history_restore,
            search::commands::search_start,
            search::commands::search_cancel,
            search::commands::search_files,
            search::commands::search_replace_apply,
            settings::commands::settings_get,
            settings::commands::settings_set,
            extensions::commands::ext_registry_list,
            extensions::commands::ext_install,
            extensions::commands::ext_cancel,
            extensions::commands::ext_uninstall,
            extensions::commands::ext_set_enabled,
            extensions::commands::ext_set_path,
            symbols::commands::symbols_index_status,
            symbols::commands::symbols_index_start,
            symbols::commands::symbols_index_stop,
            symbols::commands::symbols_document,
            symbols::commands::symbols_search,
            symbols::commands::nav_definition,
            symbols::commands::nav_references,
            symbols::commands::nav_hover,
            symbols::commands::nav_document_symbols,
            lsp::commands::lsp_status,
            lsp::commands::lsp_start,
            lsp::commands::lsp_stop,
            lsp::commands::lsp_restart,
            lsp::commands::lsp_stop_all,
            lsp::commands::lsp_doc_open,
            lsp::commands::lsp_doc_change,
            lsp::commands::lsp_doc_close,
            lsp::commands::lsp_pin_project,
            lsp::commands::nav_virtual_read,
            libsrc::commands::libsrc_sources,
            libsrc::commands::libsrc_ensure,
            libsrc::commands::libsrc_reindex,
            libsrc::commands::libsrc_cancel,
            libsrc::commands::libsrc_remove,
            libsrc::commands::libsrc_rescan,
            workspace::commands::workspace_get,
            workspace::commands::workspace_set,
            metrics::commands::system_metrics,
            runtime::health::orchestrator_health,
            metrics::commands::process_tree,
            core::emit::telemetry_emits,
            core::emit::telemetry_trace_state,
            cost::commands::system_cost,
            appicon::set_window_icon,
            tray::hide_to_tray,
            update::update_check,
            update::update_install,
            core::commands::open_log,
            core::commands::open_path,
            core::commands::reveal_path,
        ])
        .build(tauri::generate_context!())
        .expect("error while building tauri application")
        .run(|handle, event| {
            // Tear down every PTY process (and, on Unix, its process group) and
            // mark in-flight agents idle so a relaunch is clean. Idempotent, so
            // firing on multiple shutdown signals is safe.
            //
            // NOTE: this graceful path only runs for shutdowns we can intercept.
            // A force-kill/crash fires NO RunEvent — that case is covered on
            // Windows by the kill-on-close Job Object installed at startup.
            let teardown = || {
                if let Some(rt) = handle.try_state::<RuntimeService>() {
                    rt.stop_all();
                }
                if let Some(lsp) = handle.try_state::<lsp::LspService>() {
                    lsp.stop_all();
                }
                if let Some(svc) = handle.try_state::<AgentService>() {
                    let _ = svc.reset_running();
                }
            };
            match event {
                // Event loop is exiting (final).
                RunEvent::Exit => teardown(),
                // App is about to exit (e.g. last window closed / programmatic
                // exit). Tear down here too so agents die before we leave the UI.
                RunEvent::ExitRequested { .. } => teardown(),
                // A window-close path: catch it so closing the window also tears
                // agents down, even if the app lingers afterward.
                RunEvent::WindowEvent {
                    event: WindowEvent::CloseRequested { .. } | WindowEvent::Destroyed,
                    ..
                } => teardown(),
                _ => {}
            }
        });
}

//! The desktop's tests, one program: a test file is a module here, so it links once, not once a file. Run one file by its
//! name, `cargo test -p orrery-desktop --test it -j 10 -- keys::`, and read the count: a name nothing matches runs 0 tests
//! and passes. A file that needs a process of its own is a `[[test]]` in `Cargo.toml` instead, with its reason.

mod common;

mod accounts;
mod addons;
mod asks_wait;
mod boot;
mod changelog;
mod changes_dialog;
mod changes_resize;
mod chrome;
mod delete_worktree;
mod diff_stay;
mod drag;
mod ext_panes;
mod feedback_asks;
mod file_comments;
mod file_scroll;
mod file_viewers;
mod files_changes;
mod files_large;
mod files_unsaved;
mod folder_lines;
mod folders;
mod fonts;
mod git_graph;
mod goto;
mod icons;
mod keys;
mod lifecycle;
mod markdown;
mod menu;
mod menus;
mod migration;
mod migration_cmux;
mod motion;
mod named_menus;
mod nav;
mod needs_answer;
mod new_agent;
mod new_session_folder;
mod orrery_session;
mod pane;
mod pane_views;
mod path_field;
mod pause;
mod places;
mod rail;
mod rail_logo;
mod review_view;
mod screens;
mod search_view;
mod send_text;
mod session_actions;
mod session_create_remove;
mod session_dialog;
mod session_lines;
mod sessions_rail;
mod settings_agent;
mod settings_cost;
mod settings_defaults;
mod settings_skill;
mod settings_sound_trace;
mod settings_terminals;
mod settings_updates;
mod shell;
mod sidebar_sections;
mod strip;
mod tables_view;
mod tabs;
mod terminals;
mod threads;
mod trouble;
mod view_runs;
mod view_tabs;
mod web_page;
mod wheel;
mod winbuttons;
mod written_lines;

/// Cargo finds no test file by itself here (`autotests = false`): one named nowhere would never run.
#[test]
fn every_test_file_is_in_a_program() {
    let cargo = std::fs::read_to_string(common::here().join("Cargo.toml")).unwrap();
    let programs: Vec<&str> = cargo
        .split("[[test]]")
        .skip(1)
        .filter_map(|t| t.lines().find_map(|l| l.strip_prefix("name = ")))
        .map(|name| name.trim_matches('"'))
        .collect();
    let mut missing = Vec::new();
    for entry in std::fs::read_dir(common::here().join("tests")).unwrap() {
        let path = entry.unwrap().path();
        if path.extension().is_none_or(|e| e != "rs") {
            continue;
        }
        let name = path.file_stem().unwrap().to_str().unwrap();
        let line = format!("mod {name};");
        if !programs.contains(&name) && !include_str!("it.rs").lines().any(|l| l == line) {
            missing.push(format!(
                "tests/{name}.rs runs in no program: add `{line}` to tests/it.rs"
            ));
        }
    }
    assert!(missing.is_empty(), "{}", missing.join("\n"));
}

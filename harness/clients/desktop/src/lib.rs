//! The Orrery desktop client (plan 58, decision 0163): a window of its own on
//! Native Shell, over the app's node, sessions, views and components
//! (`orrery-app`). This crate holds only what the desktop draws differently:
//! its shell's TSX (`ui/`) and the window's look.

use std::{
    path::{Path, PathBuf},
    sync::{Arc, LazyLock},
    time::SystemTime,
};

use nsh_engine::{Bundle, Chunk};
use orrery_app::{
    bundles::{self, Modules},
    compile::{chunk_id, modules},
    window::Look,
};

pub mod boot;
pub mod fonts;
pub mod local_web;
pub mod session_actions;
pub mod shell_ask;
pub mod skills;

include!(concat!(env!("OUT_DIR"), "/screens.rs"));

/// What the shell may reach outside its VM: the host's functions and the clipboard, as the app's shell; and its main
/// window (`application`): the top bar is its title bar, with its own minimize, maximize and close (`ui/winbuttons.tsx`);
/// and a terminal's web and mail links, in the browser or the mail app (`openUrl`): never `file:` or another app's scheme;
/// and the system's notifications (`[notifications]`): without it nsh refused every one, silently; and sound, for
/// Orrery's own notification cue (`[notifications] cue`, `app/ui/cue.ts`). No web view: a web page is the Browser
/// extension's pane (decision 0184 §9), whose copy gets one (`bundles::pane_view`).
const CAPABILITIES: &str = r#"{ "host": ["orrery.*"], "clipboard": true, "application": true, "notifications": true, "audio": true, "openUrl": { "schemes": ["http", "https", "mailto"] } }"#;

#[cfg(test)]
mod capabilities {
    #[test]
    fn the_shell_may_show_notifications() {
        // `AppOptions { notifications: true }` alone does not grant them: nsh checks the capability.
        let caps = nsh_engine::parse_capabilities(super::CAPABILITIES).unwrap();
        assert!(caps.notifications && caps.clipboard && caps.audio);
    }

    #[test]
    fn the_shell_shows_no_web_page_itself() {
        // Decision 0184 §9: the Browser extension's pane does (`orrery_app::bundles::pane_view`).
        let access = nsh_engine::Access {
            declared: nsh_engine::parse_capabilities(super::CAPABILITIES).unwrap(),
            granted: None,
        };
        assert!(!access.allows_webview("https://example.com/x"));
    }
}

/// How many of the desktop's own screens this program holds inside, as [`bundles::built_in`].
pub fn built_in() -> usize {
    SHELL.len()
}

/// The desktop shell: `ui/main.tsx` and its modules, and the app's shell modules (its state, its node calls, its
/// components) as `app/<path>`. Built into this binary, or in a debug build read from its checkout, once.
///
/// # Errors
///
/// As [`bundles::screens`].
pub fn try_shell() -> Result<Bundle, String> {
    static OWN: LazyLock<Result<Modules, String>> = LazyLock::new(|| {
        bundles::screens(
            SHELL,
            env!("CARGO_MANIFEST_DIR"),
            "harness/clients/desktop/ui",
        )
    });
    let own = OWN.clone()?;
    let app = bundles::try_shell_modules()?;
    Ok(bundle(own.iter().copied(), app.iter().copied()))
}

/// [`try_shell`] for a test, which fails with the reason.
///
/// # Panics
///
/// When it is an error.
pub fn shell() -> Bundle {
    try_shell().unwrap_or_else(|why| panic!("{why}"))
}

fn bundle<'a>(
    own: impl Iterator<Item = (&'a str, &'a str)>,
    app: impl Iterator<Item = (&'a str, &'a str)>,
) -> Bundle {
    let mut chunks: Vec<Chunk> = own
        .map(|(rel, code)| Chunk::source(chunk_id(rel), code.to_owned()))
        .collect();
    chunks.extend(
        app.map(|(rel, code)| Chunk::source(format!("app/{}", chunk_id(rel)), code.to_owned())),
    );
    // One copy of the components: the name every view imports is the app's module.
    chunks.push(Chunk::source(
        "@getorrery/app/ui",
        "export * from \"app/sdk/ui.js\";\n".to_owned(),
    ));
    Bundle::source("import \"main.js\";\n".to_owned())
        .with_chunks(chunks)
        .with_policy(bundles::policy(CAPABILITIES))
}

/// Where the shell's sources are in a checkout: its own TSX and the app's.
fn sources(repo: &Path) -> [PathBuf; 2] {
    [
        repo.join("harness/clients/desktop/ui"),
        repo.join("harness/clients/app/ui"),
    ]
}

/// The shell compiled now from a checkout's sources (`--dev`), so an edit
/// shows without a build.
///
/// # Errors
///
/// A folder that is not a checkout, or a file that does not compile, with
/// its path and a code frame.
pub fn shell_from(repo: &Path) -> Result<Bundle, String> {
    let sets = [nsh_base::registry().into()];
    let [ui, app] = sources(repo);
    let own = modules(&ui, &sets)?;
    let app = modules(&app, &sets)?;
    if own.is_empty() || app.is_empty() {
        return Err(format!(
            "no shell in {}: give --dev the folder of an Orrery checkout",
            ui.display()
        ));
    }
    fn pairs(list: &[(String, String)]) -> impl Iterator<Item = (&str, &str)> {
        list.iter().map(|(rel, code)| (rel.as_str(), code.as_str()))
    }
    Ok(bundle(pairs(&own), pairs(&app)))
}

/// When the shell's sources last changed: `--dev` reloads when this moves.
pub fn stamp(repo: &Path) -> Option<SystemTime> {
    fn newest(dir: &Path, best: &mut Option<SystemTime>) {
        for entry in std::fs::read_dir(dir).into_iter().flatten().flatten() {
            let path = entry.path();
            if path.is_dir() {
                newest(&path, best);
            } else if let Ok(at) = entry.metadata().and_then(|m| m.modified()) {
                *best = (*best).max(Some(at));
            }
        }
    }
    let mut best = None;
    for dir in sources(repo) {
        newest(&dir, &mut best);
    }
    best
}

/// `--dev`'s command file: each line reaches the shell as a `dev.run` event (`ui/main.tsx` lists them).
pub fn dev_commands() -> PathBuf {
    std::env::temp_dir()
        .join("orrery-desktop-dev")
        .join("do.txt")
}

/// The app's id for the system. A debug build has its own: Windows starts the program that last registered an id when
/// one of its notifications is pressed, so a shared id made the installed app's notifications open the build under test.
// shortcut: a release build made by hand still shares the installed app's id, tell them apart by the install if one is run.
pub const APP_ID: &str = if cfg!(debug_assertions) {
    "dev.getorrery.desktop.debug"
} else {
    "dev.getorrery.desktop"
};

/// The Orrery home to start with: the one given, else `~/.orrery-dev` for a debug build. It never falls back to the
/// installed app's `~/.orrery`, also when Windows starts it with none of the variables it was first run with.
pub fn home(given: Option<PathBuf>) -> Option<PathBuf> {
    given.filter(|dir| !dir.as_os_str().is_empty()).or_else(|| {
        cfg!(debug_assertions)
            .then(<orrery_platform::Os as orrery_platform::Paths>::home)
            .flatten()
            .map(|dir| dir.join(".orrery-dev"))
    })
}

#[cfg(all(test, debug_assertions))]
mod debug_build {
    use std::path::PathBuf;

    #[test]
    fn a_debug_build_is_apart_from_the_installed_app() {
        assert_ne!(super::look(None).app_id, "dev.getorrery.desktop");
        for none in [None, Some(PathBuf::new())] {
            assert!(super::home(none).unwrap().ends_with(".orrery-dev"));
        }
        assert_eq!(super::home(Some("x".into())), Some(PathBuf::from("x")));
    }
}

/// The window as the desktop client opens it: with `dev`, the shell compiled from that checkout and loaded again when it is saved.
pub fn look(dev: Option<PathBuf>) -> Look {
    let base = Look {
        size: Some((1280, 800)),
        // The installer writes it beside the app; a dev window (copied to %TEMP%) takes the repo's.
        icon: std::env::current_exe()
            .ok()
            .and_then(|exe| Some(exe.parent()?.join("orrery.ico")))
            .filter(|ico| ico.is_file())
            .or_else(|| {
                dev.is_some()
                    .then(|| {
                        Path::new(env!("CARGO_MANIFEST_DIR")).join("packaging/windows/orrery.ico")
                    })
                    .filter(|ico| ico.is_file())
            }),
        ..Look::new(APP_ID, Arc::new(try_shell))
    };
    match dev {
        None => base,
        Some(repo) => {
            // The views' kit too, from the checkout (the shell's own is compiled from it below).
            bundles::dev_ui(repo.join("harness/clients/app/ui"));
            // Kept now: what a view falls back to when a later save does not compile. An error is the shell's to say.
            let _ = bundles::try_shell_modules();
            let (from, at) = (repo.clone(), repo.clone());
            Look {
                title: "Orrery (dev)".to_owned(),
                shell: Arc::new(move || shell_from(&from)),
                stamp: Some(Arc::new(move || stamp(&at))),
                commands: Some(dev_commands()),
                ..base
            }
        }
    }
}

//! The Orrery app (`orrery --ade`, decisions 0140–0148) as a library: the
//! binary `orrery-app` is `main.rs`; the headless tests drive the same parts.

pub mod attach;
pub mod bundles;
pub mod cache;
pub mod compile;
pub mod config_watch;
pub mod enabled;
pub mod extensions;
pub mod fsops;
pub mod host;
pub mod layout;
pub mod log;
pub mod machines;
pub mod menus;
pub mod node;
pub mod notify;
pub mod saved;
pub mod session;
pub mod sessions;
pub mod stored;
pub mod surfaces;
pub mod tui;
pub mod views;
pub mod wasm_views;
pub mod watches;
pub mod window;

use std::path::{Path, PathBuf};

/// What `orrery --ade` and the desktop client start with.
#[derive(Default)]
pub struct Start {
    /// The Orrery home (`ORRERY_HOME`).
    pub home: Option<PathBuf>,
    /// The node to connect to; this machine's, started when missing, by default.
    pub node: Option<String>,
    /// The workspace the agents start in; the current folder by default.
    pub workspace: Option<PathBuf>,
    /// The token a node on another machine issued.
    pub token: Option<String>,
    /// In a window (`params.window`): the cell-drawn window and the desktop client.
    pub window: bool,
    /// The desktop client (`params.desktop`, decision 0163): the components' desktop drawing, no cell font.
    pub desktop: bool,
    /// Started with `--dev` (`params.dev`): the shell says so (the board's DEV mark).
    pub dev: bool,
    /// The version the app shows (`params.version`, About). The desktop client has its own (the old ADE's line);
    /// unset: this crate's, which the harness release stamps.
    pub version: Option<String>,
    /// The node is not reached here: the caller does it once its window shows (the desktop's boot screen,
    /// `node::reach`). Unset: reached before `start` returns, as `orrery --ade` always has.
    pub node_later: bool,
}

static VERSION: std::sync::OnceLock<String> = std::sync::OnceLock::new();
/// The version the app shows: the one [`start`] was given, else this crate's.
pub fn version() -> &'static str {
    VERSION
        .get()
        .map_or(env!("CARGO_PKG_VERSION"), String::as_str)
}

/// The app's parts, started: the node connected (or why not, in the shell's `nodeError`; not tried with
/// [`Start::node_later`]), the shell's channel
/// served and its launch parameters set. The runtime lives as long as the app.
pub struct Started {
    pub core: host::Core,
    pub config: layout::AdeConfig,
    pub runtime: tokio::runtime::Runtime,
}

/// Starts the app's parts (decision 0163 §2: one startup for both clients).
///
/// # Errors
///
/// A `config-ade.toml` that does not read, or no runtime, each with what to do.
pub fn start(args: &Start) -> Result<Started, String> {
    if let Some(home) = &args.home {
        // SAFETY: set before any thread starts; every later read (and the
        // `orrery` this app runs) sees the same home.
        unsafe { std::env::set_var("ORRERY_HOME", home) };
    }
    let cwd = std::env::current_dir().ok();
    let workspace = args
        .workspace
        .clone()
        .or_else(|| {
            start_folder(
                cwd.as_deref(),
                cwd.as_deref().is_some_and(writable),
                user_home().as_deref(),
            )
        })
        .unwrap_or_else(|| PathBuf::from("."));
    let config = layout::AdeConfig::load(&workspace)?;
    let runtime = tokio::runtime::Builder::new_multi_thread()
        .worker_threads(2)
        .enable_all()
        .build()
        .map_err(|e| format!("could not start a runtime: {e}"))?;
    let core = host::Core::new(runtime.handle().clone(), workspace.clone());
    core.serve_shell();
    // Orrery's own agent, drawn natively in its tab (plan 53 F2/F3).
    session::serve(&core, args.node.clone(), args.token.clone());
    let mut params = serde_json::Map::new();
    params.insert("cwd".into(), serde_json::json!(workspace.to_string_lossy()));
    params.insert("leader".into(), serde_json::json!(config.leader));
    // The desktop's theme (`[look] theme`); the terminal ADE keeps graphite.
    params.insert(
        "theme".into(),
        serde_json::json!(config.file.look.theme.unwrap_or_default()),
    );
    let (right, left, below) = config.sizes();
    params.insert(
        "sizes".into(),
        serde_json::json!({ "right": right, "left": left, "below": below }),
    );
    params.insert(
        "mono".into(),
        serde_json::json!(
            !args.desktop
                && tui::capabilities(|k| std::env::var(k).ok()).colors
                    == nsh_platform_tui::ColorDepth::Monochrome
        ),
    );
    params.insert("window".into(), serde_json::json!(args.window));
    params.insert("desktop".into(), serde_json::json!(args.desktop));
    if args.dev {
        params.insert("dev".into(), serde_json::json!(true));
    }
    // The release stamps this crate with the harness's version (`scripts/release/bump-harness.mjs`).
    if let Some(v) = &args.version {
        let _ = VERSION.set(v.clone());
    }
    params.insert("version".into(), serde_json::json!(version()));
    if args.window
        && !args.desktop
        && let Some(font) = window::font(window::font_installed)
    {
        params.insert("font".into(), font);
    }

    // The node first; without one the shell still opens and says what to do. The desktop reaches it after its
    // window opens (`node_later`), with the steps on its boot screen.
    if !args.node_later {
        let connected = runtime.block_on(node::reach(
            args.node.as_deref(),
            args.token.as_deref(),
            core.listener(),
            false,
            |_| {},
        ));
        match connected {
            Ok(node) => *core.node.lock() = Some(node),
            Err(why) => {
                let why = why.to_string();
                log::warn("node", &format!("not connected: {why}"));
                params.insert("nodeError".into(), serde_json::json!(why));
            }
        }
    }
    core.shell.set_params(params);
    Ok(Started {
        core,
        config,
        runtime,
    })
}

/// The folder a process starts in: the app's own folder when it can hold work, else the user's home. An app
/// opened from the Finder starts in `/`, a filesystem root, which is read-only.
///
/// Pure, so the choice is tested without touching the disk: `writable` is whether `cwd` takes files
/// ([`writable`]). With no home either, the app's folder stands (the caller's own fallback).
#[must_use]
pub fn start_folder(cwd: Option<&Path>, writable: bool, home: Option<&Path>) -> Option<PathBuf> {
    match cwd {
        Some(dir) if writable && dir.parent().is_some() => Some(dir.to_path_buf()),
        _ => home.or(cwd).map(Path::to_path_buf),
    }
}

/// Whether `dir` is an existing folder that is not read-only.
pub fn writable(dir: &Path) -> bool {
    std::fs::metadata(dir).is_ok_and(|m| m.is_dir() && !m.permissions().readonly())
}

/// The user's home directory (`HOME`, else `USERPROFILE`, as `orrery-platform` reads it). Not `user_dir`, which
/// is Orrery's own folder (`ORRERY_HOME`, else `~/.orrery`).
pub fn user_home() -> Option<PathBuf> {
    ["HOME", "USERPROFILE"]
        .iter()
        .find_map(|k| std::env::var_os(k).filter(|h| !h.is_empty()))
        .map(PathBuf::from)
}

#[cfg(test)]
mod tests {
    use super::start_folder;
    use std::path::{Path, PathBuf};

    #[test]
    fn a_writable_app_folder_is_kept_and_a_root_or_read_only_one_gives_way_to_home() {
        let dir = Path::new(if cfg!(windows) { "C:\\work" } else { "/work" });
        let root = Path::new(if cfg!(windows) { "C:\\" } else { "/" });
        let home = Path::new("/home/me");
        assert_eq!(
            start_folder(Some(dir), true, Some(home)),
            Some(dir.to_path_buf())
        );
        assert_eq!(
            start_folder(Some(dir), false, Some(home)),
            Some(home.to_path_buf())
        );
        assert_eq!(
            start_folder(Some(root), true, Some(home)),
            Some(home.to_path_buf())
        );
        // No home: the app's folder stands, even a root one.
        assert_eq!(
            start_folder(Some(root), true, None),
            Some(root.to_path_buf())
        );
        assert_eq!(
            start_folder(None, true, Some(home)),
            Some(PathBuf::from(home))
        );
        assert_eq!(start_folder(None, false, None), None);
    }
}

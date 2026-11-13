//! Resolving the five configuration layers, for the commands that answer from
//! them rather than from a running kernel.
//!
//! `permissions explain`, `config explain` and `init` all need the same thing —
//! the layers on disk, merged, with provenance — and none of them needs a
//! model, a session or a provider. That is the whole reason they are here and
//! not on [`Session`](crate::session::Session): explaining a rule must work in
//! a repository with no API key in sight, which is also why every test for them
//! runs with a sandboxed `HOME` and no `--provider`.

use std::io::IsTerminal;
use std::path::Path;

use orrery_client_host::{ClientCatalog, Role};
use orrery_config::{ConfigPaths, ResolvedConfig, StartupCtx, TrustSource};
use orrery_policy::ResolvedRules;
use orrery_proto::{Choice, StackDir, Surface, SurfaceKind, TextStyle};

use crate::args::Cli;
use crate::ask;
use crate::exit::{Exit, fail};
use crate::style::Report;

/// Resolve the layers for the workspace the flags name.
///
/// Exits 2 when a layer will not parse or a named profile does not exist —
/// both are things the person typed or wrote, not failures of the harness. The
/// error already names the file and the line.
pub fn resolve(cli: &Cli) -> ResolvedConfig {
    resolve_with(cli, cli.profile.as_deref())
}

/// The same, for a command with a `--profile` of its own — `init` — where the
/// subcommand's flag wins over the global one.
pub fn resolve_with(cli: &Cli, profile: Option<&str>) -> ResolvedConfig {
    let resolved = resolve_quietly(cli, profile);
    narrate(cli, &resolved);
    resolved
}

/// Say what the layers' outcome means for this run: the trust notice and the
/// manifest's notes, once per process however many times a command resolves.
pub(crate) fn narrate(cli: &Cli, resolved: &ResolvedConfig) {
    // Narration, on stderr: a workspace that is not trusted answers from the
    // user layer alone, and somebody staring at an answer that ignores the file
    // in front of them deserves to be told why.
    if !resolved.trust.is_trusted() && first_time("trust") {
        // The last `eprintln!` in the binary that did not go through `style`,
        // and it showed: it printed the path twice - once as the subject and
        // again inside the parenthetical - wrapped into a paragraph, and never
        // said the one thing a person wants, which is how to make it stop.
        let path = workspace(cli).display().to_string();
        crate::style::Report::warning("this workspace is not trusted")
            .step("trust it", format!("orrery trust grant {path}"))
            .note(resolved.trust_why.why.clone())
            .note("until then its own config, extensions and interceptors do not load")
            .eprint();
    }
    for note in &resolved.manifest.notes {
        if first_time(note) {
            crate::style::Report::warning(note.clone()).eprint();
        }
    }
}

/// Whether `what` has not been said yet in this process (and is now).
fn first_time(what: &str) -> bool {
    static SAID: std::sync::Mutex<std::collections::BTreeSet<String>> =
        std::sync::Mutex::new(std::collections::BTreeSet::new());
    SAID.lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
        .insert(what.to_owned())
}

/// The same, saying nothing about the outcome.
///
/// Every command resolves the layers once for its real work; [`clients`]
/// resolves them again, earlier, only to find out which renderers exist. That
/// second pass must stay silent, or a person in an untrusted workspace is told
/// so twice for one command.
///
/// It may still *ask*: [`ask_about_trust`] runs here rather than in
/// [`resolve_with`] so that whichever pass comes first is the one that puts the
/// question, and every pass after it reads the answer back out of the store.
pub fn resolve_quietly(cli: &Cli, profile: Option<&str>) -> ResolvedConfig {
    let resolved = resolve_answering(cli, profile, None);
    match ask_about_trust(cli, &resolved) {
        Some(answer) => resolve_answering(cli, profile, Some(answer)),
        None => resolved,
    }
}

/// One resolution, with an answer to store if there is one.
pub(crate) fn resolve_answering(
    cli: &Cli,
    profile: Option<&str>,
    answer: Option<bool>,
) -> ResolvedConfig {
    let mut paths = ConfigPaths::for_workspace(workspace(cli));
    if let Some(cwd) = &cli.cwd {
        paths = paths.with_cwd(cwd);
    }
    let mut ctx = StartupCtx::new(paths);
    if let Some(profile) = profile {
        ctx = ctx.with_profile(profile.to_owned());
    }
    if let Some(answer) = answer {
        ctx = ctx.with_answer(answer);
    }
    orrery_config::resolve(&ctx).unwrap_or_else(|e| fail(Exit::Usage, e))
}

/// Ask, once, whether this workspace is trusted — and store the answer.
///
/// # Why the question exists
///
/// `orrery_config::resolve` is deliberately unable to prompt: it is handed an
/// answer or it is not, because a function that can block on a human is a
/// function no test and no server can call. `StartupCtx::with_answer` has been
/// the seam for that answer since the trust store was written, and until now
/// **nothing filled it**. A person who ran `orrery` in their own repository got
/// a warning telling them to go and run a second command, which is a strange
/// thing to be told by a program that is already talking to them.
///
/// # When it does not ask
///
/// Silence is the right answer more often than the question is:
///
/// - Somebody has already answered — a stored answer, `trust.auto`, or a
///   managed `trust.mode = "never"` that is not theirs to overrule. Only
///   [`TrustSource::Unanswered`] is an open question.
/// - There is nothing to load. A directory with no `.orrery` in it has no
///   workspace layer, no extensions and no interceptors, so "do you trust it"
///   is a question about nothing. `cd ~/Downloads && orrery` must not ask.
/// - Nobody is there: stdin or stderr is not a terminal. A prompt down a pipe
///   is a hang, and the one thing worse than an unasked question is a command
///   that never returns.
/// - The output is machine-readable (`--json`, `--ui json`). A question is not
///   JSON, and the caller is a program.
fn ask_about_trust(cli: &Cli, resolved: &ResolvedConfig) -> Option<bool> {
    let root = workspace(cli);
    let cwd = cli.cwd.clone().unwrap_or_else(|| root.clone());
    let machine = cli.json || cli.ui.as_deref() == Some("json");
    let interactive = std::io::stdin().is_terminal() && std::io::stderr().is_terminal();
    if !should_ask(resolved, &root, &cwd, machine, interactive) {
        return None;
    }

    let answer = put(
        cli,
        resolved,
        &trust_surface(resolved, &root, &cwd),
        Some(trust_element(resolved, &root, &cwd)),
    )? == YES;
    if answer {
        Report::success(format!("{} is trusted", root.display()))
            .step("take it back", "orrery trust revoke")
            .note("its own configuration, extensions and interceptors load from now on")
            .eprint();
    }
    Some(answer)
}

/// Put the question to whichever client is active, and fall back to the bare
/// terminal when that client cannot be the one to ask.
///
/// # Which catalog
///
/// The one built from `resolved` — the layers **already** in force — and not
/// from [`clients`], which would resolve again and ask again, forever. That is
/// not only how the recursion is avoided, it is the right catalog: the
/// workspace is untrusted at this point, so its own renderers are not in it. A
/// trust prompt drawn by a renderer the untrusted workspace supplied would be a
/// prompt the answer's subject got to design.
fn put(
    cli: &Cli,
    resolved: &ResolvedConfig,
    surface: &Surface,
    element: Option<(String, serde_json::Value)>,
) -> Option<String> {
    let catalog = crate::ui::catalog(resolved);
    let active = crate::ui::resolve(
        cli.ui.as_deref(),
        crate::ui::config_default(resolved).as_deref(),
        cli.json,
        crate::ui::stdout_is_tty(),
        &catalog,
    )
    .ok();

    if let Some(def) = active {
        match ask::through_as(&def, surface, element) {
            Ok(answer) => return Some(answer),
            // Nothing this client can do about it; the terminal still can.
            Err(ask::Unanswered::NoRenderer(_)) => {}
            // It asked, and there is no answer. Asking again in another
            // renderer would be asking somebody who has just declined to say.
            Err(_) => return None,
        }
    }
    ask::question(surface).ok()
}

/// The value the trusting answer carries. `"yes"`/`"no"` and not `true`/`false`
/// because a [`Choice`] carries a string, and because these two are what the
/// intent an Ink or ratatui client sends back would read.
const YES: &str = "yes";
const NO: &str = "no";

/// The question, as the surface every client already knows how to draw.
///
/// A [`SurfaceKind::Stack`]: the files the answer is about, then the question.
/// The facts are surfaces of their own rather than newlines inside `prompt`,
/// so a client lays them out instead of printing somebody else's formatting.
///
/// `default` is [`NO`], and both widgets start their cursor on the default. The
/// answer somebody gets by pressing Enter, by letting a deadline pass, or by
/// not understanding the question is the answer that loads no unvetted code.
fn trust_surface(resolved: &ResolvedConfig, root: &Path, cwd: &Path) -> Surface {
    let mut children: Vec<Surface> = vec![text(&root.display().to_string(), TextStyle::Code)];

    let skipped = resolved.ledger.skipped_for_trust();
    for file in skipped.iter().take(4) {
        children.push(text(&file.path.display().to_string(), TextStyle::Code));
    }
    if skipped.len() > 4 {
        children.push(text(
            &format!("and {} more", skipped.len() - 4),
            TextStyle::Muted,
        ));
    }
    for found in project_text(resolved, root, cwd) {
        children.push(text(&found, TextStyle::Code));
    }
    children.push(text(
        "its configuration, extensions and interceptors would run as you, and its instructions and skills would reach the model",
        TextStyle::Muted,
    ));

    children.push(Surface::new(SurfaceKind::Question {
        prompt: "Do you trust this workspace?".to_owned(),
        choices: vec![
            Choice {
                value: YES.to_owned(),
                label: "Yes, load its configuration".to_owned(),
            },
            Choice {
                value: NO.to_owned(),
                label: "No, run on my user configuration alone".to_owned(),
            },
        ],
        multi: false,
        free: false,
        default: Some(NO.to_owned()),
        deadline_ms: None,
    }));

    Surface::new(SurfaceKind::Stack {
        dir: StackDir::Column,
        title: None,
        collapsed: false,
        children,
    })
}

/// The same question as the design's `trust` element (decision 0007): the
/// folder, the files trust would load, and the answers in the question's
/// order, the cursor on the safe one.
fn trust_element(
    resolved: &ResolvedConfig,
    root: &Path,
    cwd: &Path,
) -> (String, serde_json::Value) {
    let skipped = resolved.ledger.skipped_for_trust();
    let mut files: Vec<String> = skipped
        .iter()
        .take(4)
        .map(|f| f.path.display().to_string())
        .collect();
    if skipped.len() > 4 {
        files.push(format!("and {} more", skipped.len() - 4));
    }
    files.extend(project_text(resolved, root, cwd));
    (
        "trust".to_owned(),
        serde_json::json!({
            "path": root.display().to_string(),
            "files": files,
            "options": ["Yes, load its configuration", "No, run on my user configuration alone"],
            "selected": 1,
        }),
    )
}

fn text(value: &str, style: TextStyle) -> Surface {
    Surface::new(SurfaceKind::Text {
        value: value.to_owned(),
        style: Some(style),
    })
}

/// The workspace root the flags name.
fn workspace(cli: &Cli) -> std::path::PathBuf {
    cli.workspace.clone().unwrap_or_else(|| {
        std::env::current_dir().unwrap_or_else(|e| fail(Exit::Usage, format!("no workspace: {e}")))
    })
}

/// Every client the layers in force describe.
///
/// Which renderer runs is decided before a kernel, a session or a provider
/// exists â€” `--ui` may name a program to spawn instead of a renderer to link â€”
/// so the set has to come from the layers alone, exactly as `permissions
/// explain` does.
#[must_use]
pub fn clients(cli: &Cli) -> ClientCatalog {
    crate::ui::catalog(&resolve_quietly(cli, cli.profile.as_deref()))
}

/// `[ui] default`, the layers' answer to "which client when `--ui` is not
/// given". Writing it by hand does what `--ui <id>` does (decision 0003).
#[must_use]
pub fn ui_default(cli: &Cli) -> Option<String> {
    crate::ui::config_default(&resolve_quietly(cli, cli.profile.as_deref()))
}

/// The permission rules in force for these flags.
///
/// **The one place the rules are chosen.** `permissions explain` prints what
/// this returns and `cmd::setup` hands the very same set to the kernel, so the
/// verdict a person is shown and the decision a turn makes cannot disagree.
/// They did, for every round before this one: the explanation read the layers
/// and the kernel ran on a hardcoded default, which is a permission system that
/// reports a denial it does not enforce.
///
/// `--profile` folds that profile's permission shorthands in, on both sides.
#[must_use]
pub fn rules(cli: &Cli, resolved: &ResolvedConfig) -> ResolvedRules {
    let rules = if cli.profile.is_some() {
        resolved.rules_in_force()
    } else {
        resolved.policy()
    };
    rules.unwrap_or_else(|e| fail(Exit::Usage, e))
}

/// Whether the person asked for machine-readable output.
#[must_use]
pub fn wants_json(cli: &Cli) -> bool {
    if cli.json {
        return true;
    }
    // By role, not by name. A core crate that tested `--ui json` would be
    // naming one renderer out of a set anybody may add to; what this actually
    // asks is "did they select something machine-readable".
    let Some(name) = cli.ui.as_deref() else {
        return false;
    };
    clients(cli)
        .get(name)
        .is_some_and(|def| def.role == Role::Machine)
}

/// Whether there is an open question and somebody to put it to.
///
/// Split out from [`ask_about_trust`] because it is the part with the rules in
/// it, and the part that must not need a terminal to be tested.
fn should_ask(
    resolved: &ResolvedConfig,
    root: &Path,
    cwd: &Path,
    machine: bool,
    interactive: bool,
) -> bool {
    if resolved.trust.is_trusted() || resolved.trust_why.source != TrustSource::Unanswered {
        return false;
    }
    if machine || !interactive {
        return false;
    }
    !resolved.ledger.skipped_for_trust().is_empty()
        || root.join(orrery_config::layer::CONFIG_DIR).is_dir()
        || !project_text(resolved, root, cwd).is_empty()
}

/// What a project would put in front of the model once it is trusted: in each
/// folder from the root down to the working folder, its instruction file, the
/// first of `instructions.files`, and its skills (decisions 0116, 0117,
/// `H2-Sessions-27-trust`). Each is named from the root.
fn project_text(resolved: &ResolvedConfig, root: &Path, cwd: &Path) -> Vec<String> {
    let files = orrery_harness::config::top_settings(resolved, cwd).files;
    let mut folders = orrery_harness::top::folders_down_to(root, cwd);
    if folders.is_empty() {
        folders.push(root.to_path_buf());
    }
    let mut out = Vec::new();
    for dir in &folders {
        let shown = dir
            .strip_prefix(root)
            .map_or_else(|_| String::new(), |p| p.display().to_string());
        let from_root = if shown.is_empty() {
            String::new()
        } else {
            format!("{}/", shown.replace('\\', "/"))
        };
        if let Some(file) = orrery_harness::top::instruction_file(dir, &files)
            && let Some(name) = file.file_name()
        {
            out.push(format!("{from_root}{}", name.to_string_lossy()));
        }
        for skills in [".orrery/skills", ".agents/skills"] {
            let Ok(entries) = std::fs::read_dir(dir.join(skills)) else {
                continue;
            };
            let count = entries
                .flatten()
                .filter(|e| {
                    let path = e.path();
                    path.join("SKILL.md").is_file() || path.extension().is_some_and(|x| x == "md")
                })
                .count();
            if count > 0 {
                out.push(format!(
                    "{from_root}{skills}/ ({count} {})",
                    if count == 1 { "skill" } else { "skills" }
                ));
            }
        }
    }
    out
}

#[cfg(test)]
mod narration {
    /// `orrery ext list` resolved three times and said "not trusted" three times.
    #[test]
    fn the_trust_notice_is_said_once_per_process() {
        let key = "trust notice under test";
        assert!(super::first_time(key));
        assert!(!super::first_time(key));
        assert!(!super::first_time(key));
    }
}

#[cfg(test)]
mod asking {
    use std::path::Path;

    use orrery_config::{ConfigPaths, ResolvedConfig, StartupCtx, TrustSource};
    use orrery_proto::{Surface, SurfaceKind};

    use super::{NO, YES, project_text, should_ask, trust_surface};

    /// A workspace and a user directory beside it, never inside it.
    fn sandbox() -> (tempfile::TempDir, std::path::PathBuf, std::path::PathBuf) {
        let dir = tempfile::tempdir().expect("a temp dir");
        let base = dir.path().to_path_buf();
        let root = base.join("workspace");
        let home = base.join("home/.orrery");
        std::fs::create_dir_all(&root).unwrap();
        std::fs::create_dir_all(&home).unwrap();
        (dir, root, home)
    }

    fn resolve_in(root: &Path, home: &Path) -> ResolvedConfig {
        orrery_config::resolve(&StartupCtx::new(ConfigPaths::sandboxed(root, home)))
            .expect("a session starts")
    }

    #[test]
    fn a_workspace_with_its_own_config_is_asked_about() {
        let (_dir, root, home) = sandbox();
        std::fs::create_dir_all(root.join(".orrery")).unwrap();
        std::fs::write(
            root.join(".orrery/config.toml"),
            "model = \"theirs\"
",
        )
        .unwrap();

        let resolved = resolve_in(&root, &home);
        assert_eq!(resolved.trust_why.source, TrustSource::Unanswered);
        assert!(should_ask(&resolved, &root, &root, false, true));
    }

    /// `cd ~/Downloads && orrery`. There is no workspace layer, no extension
    /// and no interceptor here, so there is nothing the answer would change.
    #[test]
    fn a_directory_with_nothing_in_it_is_not_asked_about() {
        let (_dir, root, home) = sandbox();
        let resolved = resolve_in(&root, &home);
        assert!(!should_ask(&resolved, &root, &root, false, true));
    }

    /// An empty `.orrery/` still counts: extensions and interceptors live there
    /// too, and they are discovered from the directory, not from a config file.
    #[test]
    fn an_orrery_directory_alone_is_enough_to_ask() {
        let (_dir, root, home) = sandbox();
        std::fs::create_dir_all(root.join(".orrery/extensions")).unwrap();
        let resolved = resolve_in(&root, &home);
        assert!(should_ask(&resolved, &root, &root, false, true));
    }

    /// What would load, by `instructions.files` and from the root down to the
    /// working folder, and nothing above the root.
    #[test]
    fn the_question_names_what_would_load_down_to_the_working_folder() {
        let (dir, root, home) = sandbox();
        let write = |path: std::path::PathBuf, text: &str| {
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(path, text).unwrap();
        };
        write(
            home.join("config.toml"),
            "[instructions]\nfiles = [\"RULES.md\"]\n",
        );
        write(dir.path().join("RULES.md"), "above the root");
        write(root.join("RULES.md"), "x");
        write(root.join("AGENTS.md"), "not in the list");
        write(root.join("sub/.agents/skills/shared/SKILL.md"), "x");
        write(root.join("sub/deep/RULES.md"), "x");
        write(root.join("elsewhere/RULES.md"), "not on the way down");
        let deep = root.join("sub/deep");

        let resolved = resolve_in(&root, &home);
        assert_eq!(
            project_text(&resolved, &root, &deep),
            vec![
                "RULES.md",
                "sub/.agents/skills/ (1 skill)",
                "sub/deep/RULES.md"
            ]
        );
    }

    /// A subfolder's file is a reason to ask only from that subfolder, and a
    /// name outside `instructions.files` is no reason at all.
    #[test]
    fn a_subfolders_file_is_enough_to_ask_from_there() {
        let (_dir, root, home) = sandbox();
        let sub = root.join("sub");
        std::fs::create_dir_all(&sub).unwrap();
        std::fs::write(root.join("NOTES.md"), "not an instruction file").unwrap();
        std::fs::write(sub.join("CLAUDE.md"), "x").unwrap();

        let resolved = resolve_in(&root, &home);
        assert!(should_ask(&resolved, &root, &sub, false, true));
        assert!(!should_ask(&resolved, &root, &root, false, true));
    }

    /// The two ways there is nobody to ask. A prompt written down a pipe is a
    /// hang, and a prompt in the middle of JSON is corrupt output.
    #[test]
    fn nobody_to_ask_means_no_question() {
        let (_dir, root, home) = sandbox();
        std::fs::create_dir_all(root.join(".orrery")).unwrap();
        std::fs::write(
            root.join(".orrery/config.toml"),
            "model = \"theirs\"
",
        )
        .unwrap();
        let resolved = resolve_in(&root, &home);

        assert!(
            !should_ask(&resolved, &root, &root, false, false),
            "not a terminal"
        );
        assert!(!should_ask(&resolved, &root, &root, true, true), "--json");
    }

    /// Answered once is answered. Being asked again every run is what the
    /// store exists to prevent.
    #[test]
    fn an_answered_workspace_is_not_asked_about_again() {
        let (_dir, root, home) = sandbox();
        std::fs::create_dir_all(root.join(".orrery")).unwrap();
        std::fs::write(
            root.join(".orrery/config.toml"),
            "model = \"theirs\"
",
        )
        .unwrap();

        for answer in [true, false] {
            let stored = orrery_config::resolve(
                &StartupCtx::new(ConfigPaths::sandboxed(&root, &home)).with_answer(answer),
            )
            .expect("a session starts");
            assert_eq!(stored.trust_why.source, TrustSource::Stored);
            assert!(
                !should_ask(&stored, &root, &root, false, true),
                "answered {answer}, so it is not asked again"
            );
        }
    }

    /// The question is a surface, not a `println!`: the ratatui `question`
    /// widget and the Ink `<QuestionSurface>` draw *this* value, and both start
    /// their cursor on `default`.
    #[test]
    fn the_question_is_a_question_surface_defaulting_to_no() {
        let (_dir, root, home) = sandbox();
        std::fs::create_dir_all(root.join(".orrery")).unwrap();
        std::fs::write(
            root.join(".orrery/config.toml"),
            "model = \"theirs\"
",
        )
        .unwrap();
        let resolved = resolve_in(&root, &home);

        let surface = trust_surface(&resolved, &root, &root);
        surface.validate().expect("a client would accept it");

        let SurfaceKind::Stack { children, .. } = &surface.kind else {
            panic!("the facts and the question, laid out: {surface:?}");
        };
        let question = children.last().expect("the question is last");
        let SurfaceKind::Question {
            choices,
            default,
            multi,
            free,
            ..
        } = &question.kind
        else {
            panic!("the last child is the question: {question:?}");
        };

        assert_eq!(default.as_deref(), Some(NO), "not deciding must not trust");
        assert!(!multi && !free, "two answers, and only those two");
        let values: Vec<&str> = choices.iter().map(|c| c.value.as_str()).collect();
        assert_eq!(values, vec![YES, NO]);

        // The file it is about is named, so the answer is about something a
        // person can go and read.
        let named = children.iter().any(|c| match &c.kind {
            SurfaceKind::Text { value, .. } => value.ends_with("config.toml"),
            _ => false,
        });
        assert!(named, "the withheld file is on the surface: {children:?}");
    }

    /// The same value carries the facts, so `--json` and a linked client get
    /// what the terminal got rather than a reconstruction of it.
    #[test]
    fn the_surface_survives_the_wire() {
        let (_dir, root, home) = sandbox();
        std::fs::create_dir_all(root.join(".orrery")).unwrap();
        let resolved = resolve_in(&root, &home);

        let surface = trust_surface(&resolved, &root, &root);
        let json = serde_json::to_value(&surface).expect("it serialises");
        let back: Surface = serde_json::from_value(json).expect("and comes back");
        assert_eq!(back, surface);
    }
}

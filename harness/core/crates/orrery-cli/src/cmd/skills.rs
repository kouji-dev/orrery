//! `orrery skills` - what the discovery pass found, and what each one asks for.
//!
//! # Why this command exists
//!
//! A skill is documentation that can run code. `orrery-skills` makes that safe
//! — a skill's `scripts/` run under a declared grant, brokered and audited,
//! and a skill with no declared grant cannot run a script at all — and until
//! this command landed none of it was visible from the binary. "Which skills
//! are in force, and which of them may execute something" is the question the
//! design exists to answer, so it needs somewhere to be asked.
//!
//! # The grant column is the point
//!
//! `list` prints what each skill's scripts may do, or `-` when they may do
//! nothing. Everywhere else a bundled script runs with the user's full
//! privileges; here the absence of a grant is a visible, ordinary state.
//!
//! # No kernel, no provider
//!
//! Discovery is a read of the layer directories. It does not need a model, and
//! this command does not build one.
//!
//! Implementation plan: `harness/docs/plans/13-skills-mcp.md`, rendered by
//! `harness/docs/plans/17-cli.md` task 11.

use orrery_skills::discover::{LayerRoot, Settings};
use orrery_skills::{SkillRef, SkillSettings};

use crate::args::{Cli, SkillsCommand};
use crate::cmd::layers;
use crate::exit::{Exit, fail_with};
use crate::style;

/// Dispatch a `skills` subcommand.
pub fn dispatch(cli: &Cli, command: &SkillsCommand) -> ! {
    match command {
        SkillsCommand::List { agent } => list(cli, agent.as_deref()),
        SkillsCommand::Show { name } => show(cli, name),
    }
}

/// Every skill in force, with its layer and what its scripts may do.
fn list(cli: &Cli, agent: Option<&str>) -> ! {
    let found = discover(cli);
    // `for_agent` is not "list then refuse": a skill scoped elsewhere is
    // **absent** from that agent's context, so it is absent here too.
    let owned: Vec<SkillRef>;
    let skills: Vec<&SkillRef> = match agent {
        Some(agent) => found.skills.for_agent(agent),
        None => {
            owned = found.skills.all().to_vec();
            owned.iter().collect()
        }
    };

    // `--json` first and alone: its stdout is somebody's parser, so it gets no
    // header, no colour and no column padding.
    if layers::wants_json(cli) {
        for skill in &skills {
            println!("{}", skill_json(skill));
        }
        problems(&found);
        Exit::Ok.exit();
    }

    if skills.is_empty() {
        style::Report::warning("no skills found in the layers in force")
            .step("see which layers are in force", "orrery config explain skills")
            .note("a skill is a `SKILL.md` under `<layer>/skills/<name>/`")
            .eprint();
        problems(&found);
        Exit::Ok.exit();
    }

    // The widths are measured on the **unpainted** text and the padding is
    // applied **before** the paint: an escape byte has length in a `String` and
    // no width on screen, so a cell padded after painting is indented by the
    // size of its own colour codes.
    let rows: Vec<[String; 4]> = skills
        .iter()
        .map(|s| {
            [
                s.name.clone(),
                format!("{:?}", s.layer).to_lowercase(),
                // A dash, never a blank: "this skill may run nothing" is a
                // state somebody decided, and an empty cell reads as a bug.
                if s.grant.is_some() { "scripts" } else { "-" }.to_owned(),
                s.description.lines().next().unwrap_or_default().to_owned(),
            ]
        })
        .collect();
    let name_w = column(&rows, 0, "SKILL");
    let layer_w = column(&rows, 1, "LAYER");
    let scripts_w = column(&rows, 2, "SCRIPTS");

    println!(
        "{}  {}  {}  {}",
        style::strong(&format!("{:<w$}", "SKILL", w = name_w)),
        style::strong(&format!("{:<w$}", "LAYER", w = layer_w)),
        style::strong(&format!("{:<w$}", "SCRIPTS", w = scripts_w)),
        style::strong("DESCRIPTION")
    );
    for row in &rows {
        let scripts = format!("{:<w$}", row[2], w = scripts_w);
        println!(
            "{}  {}  {}  {}",
            style::id(&format!("{:<w$}", row[0], w = name_w)),
            style::quiet(&format!("{:<w$}", row[1], w = layer_w)),
            // The one column this design adds: green when a skill may execute
            // something, quiet when it may not.
            if row[2].starts_with('-') {
                style::quiet(&scripts)
            } else {
                style::good(&scripts)
            },
            style::quiet(&row[3])
        );
    }
    problems(&found);
    Exit::Ok.exit()
}

/// How wide a column has to be: its widest cell, or its own header.
fn column(rows: &[[String; 4]], index: usize, header: &str) -> usize {
    rows.iter()
        .map(|r| r[index].len())
        .chain([header.len()])
        .max()
        .unwrap_or(0)
}

/// One skill, machine-readable. Byte for byte what it was before the listing
/// grew columns, because a pipeline reading this never asked for a table.
fn skill_json(skill: &SkillRef) -> serde_json::Value {
    serde_json::json!({
        "name": skill.name,
        "description": skill.description,
        "layer": format!("{:?}", skill.layer).to_lowercase(),
        "path": skill.path.display().to_string(),
        "scope": skill.scope,
        // `null`, not `{}`: a skill whose scripts cannot run is a
        // different thing from one granted nothing in particular.
        "grant": skill.grant,
    })
}

/// A skill that would not parse is one skill missing, never a failed command —
/// but it is said out loud, on stderr, where `--json` stdout cannot swallow it.
fn problems(found: &orrery_skills::discover::Found) {
    for problem in &found.problems {
        eprintln!("{} {problem}", style::caution("orrery:"));
    }
}

/// One skill: its front matter, and the body an agent would be given.
fn show(cli: &Cli, name: &str) -> ! {
    let found = discover(cli);
    let Some(skill) = found.skills.get(name) else {
        fail_with(
            Exit::Usage,
            &style::Report::failure(format!("no skill `{name}`"))
                .step("see what there is", "orrery skills list"),
        );
    };
    let doc = orrery_skills::parse::skill_file(&skill.path)
        .unwrap_or_else(|e| crate::exit::fail(Exit::Usage, e));

    if layers::wants_json(cli) {
        println!(
            "{}",
            serde_json::json!({
                "name": doc.name,
                "description": doc.description,
                "path": doc.path.display().to_string(),
                "layer": format!("{:?}", skill.layer).to_lowercase(),
                "grant": skill.grant,
                "body": doc.body,
            })
        );
        Exit::Ok.exit();
    }

    // One label column, so every value starts in the same place.
    let field = |label: &str| style::strong(&format!("{label:<11}"));
    println!("{} {}", field("name"), style::id(&doc.name));
    println!("{} {}", field("description"), style::quiet(&doc.description));
    println!(
        "{} {}",
        field("layer"),
        style::quiet(&format!("{:?}", skill.layer).to_lowercase())
    );
    println!(
        "{} {}",
        field("path"),
        style::path(&doc.path.display().to_string())
    );
    match &skill.grant {
        Some(_) => println!(
            "{} {}",
            field("scripts"),
            style::good("run under a declared grant")
        ),
        None => println!(
            "{} {}",
            field("scripts"),
            style::caution("cannot run: no grant declared")
        ),
    }
    println!();
    println!("{}", doc.body);
    Exit::Ok.exit()
}

/// Discover over the layers in force.
///
/// The same layer roots `config explain` resolves, so a skill this command
/// lists is a skill that configuration would have loaded — not a second walk
/// that can disagree with the first.
///
/// The settings come from configuration too, and they have to: the `SKILL.md`
/// format is adopted **unchanged**, so `scope` and `grant` are not front-matter
/// keys. A skill cannot grant itself anything; somebody with a config file has
/// to, which is the whole reason a skill here is safer than a skill anywhere
/// else.
fn discover(cli: &Cli) -> orrery_skills::discover::Found {
    discover_in(&layers::resolve(cli))
}

/// The same, off layers somebody has already resolved.
///
/// `cmd::setup` calls this so the skills a turn is given are the skills this
/// command prints. They were two different things: `orrery skills list` walked
/// the layer roots and `KernelConfig::skills` stayed empty, so a skill was
/// documentation the model never saw.
pub(crate) fn discover_in(
    resolved: &orrery_config::ResolvedConfig,
) -> orrery_skills::discover::Found {
    let roots: Vec<LayerRoot> = resolved
        .layers
        .iter()
        .filter_map(|l| {
            l.path.parent().map(|dir| LayerRoot {
                layer: l.layer,
                dir: dir.to_path_buf(),
            })
        })
        .collect();
    orrery_skills::discover(&roots, &settings(resolved))
}

/// What configuration says about each skill, by name.
///
/// `[skills.<name>]` with `scope` and `grant` under it. Read back out of the
/// flattened, provenanced values rather than re-parsing the files, so what this
/// command reports is what the layers actually resolved to.
fn settings(resolved: &orrery_config::ResolvedConfig) -> Settings {
    let mut out = Settings::new();
    for key in resolved.values.keys_under("skills") {
        let mut parts = key.split('.').skip(1);
        let Some(name) = parts.next() else { continue };
        if out.contains_key(name) {
            continue;
        }
        let mut table = toml::map::Map::new();
        for field in ["scope", "grant"] {
            if let Some(slot) = resolved.values.winner(&format!("skills.{name}.{field}")) {
                table.insert(field.to_owned(), slot.value.clone());
            }
        }
        if table.is_empty() {
            continue;
        }
        match toml::Value::Table(table).try_into::<SkillSettings>() {
            Ok(settings) => {
                out.insert(name.to_owned(), settings);
            }
            // A malformed `[skills.<name>]` is one skill's settings missing,
            // said out loud, not a failed command. One thought per line: the
            // parser's own message wraps, and the layer that wrote the table is
            // the part a person can act on.
            Err(e) => style::Report::warning(format!("`[skills.{name}]` did not parse"))
                .step(
                    "see where it is written",
                    format!("orrery config explain skills.{name}"),
                )
                .note(
                    e.to_string()
                        .lines()
                        .next()
                        .unwrap_or_default()
                        .to_owned(),
                )
                .eprint(),
        }
    }
    out
}

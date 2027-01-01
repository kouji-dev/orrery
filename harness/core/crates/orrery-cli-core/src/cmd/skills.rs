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

use std::io::{IsTerminal, Write};
use std::path::{Path, PathBuf};

use orrery_config::ade::Accounts;
use orrery_config::skills_install::{self, SkillsInstall};
use orrery_skills::agents::{self, Place};
use orrery_skills::discover::Settings;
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
        SkillsCommand::Install { agents, yes } => install(cli, agents, *yes),
        SkillsCommand::Update { agents } => update(cli, agents),
        SkillsCommand::Uninstall { agents, yes } => uninstall(cli, agents, *yes),
        SkillsCommand::Status => status(cli),
    }
}

/// The home the agent CLIs keep their folders in.
fn home() -> PathBuf {
    <orrery_platform::Os as orrery_platform::Paths>::home().unwrap_or_else(|| {
        crate::exit::fail(Exit::Usage, "no home directory: set HOME or USERPROFILE")
    })
}

/// The person's accounts whose folders get the skill too, and the rows that do not hold.
fn accounts(home: &Path) -> Accounts {
    orrery_config::ade::accounts(|id| agents::agent(id).map(|a| a.usual(home)))
}

/// Every place of each of `agents`, its accounts' included.
fn places(chosen: &[&'static agents::Agent], home: &Path) -> Vec<Place> {
    let accounts = accounts(home).rows;
    chosen
        .iter()
        .flat_map(|a| agents::places(a, home, &accounts))
        .collect()
}

/// `~/.orrery/config.toml` (`ORRERY_HOME` when set), where `skills.install` is written.
fn config_file() -> PathBuf {
    orrery_config::layer::user_dir()
        .map(|d| d.join(orrery_config::CONFIG_FILE))
        .unwrap_or_else(|| {
            crate::exit::fail(Exit::Usage, "no home directory: set HOME or USERPROFILE")
        })
}

/// The agents `--agent` names, each known and on this machine; refused with the fix otherwise.
fn named(ids: &[String], home: &Path) -> Vec<&'static agents::Agent> {
    let known = || {
        agents::AGENTS
            .iter()
            .map(|a| a.id)
            .collect::<Vec<_>>()
            .join(", ")
    };
    ids.iter()
        .map(|id| match agents::agent(id) {
            None => fail_with(
                Exit::Usage,
                &style::Report::failure(format!("no agent CLI `{id}`"))
                    .note(format!("Orrery writes its skill for: {}", known()))
                    .step("see which are on this machine", "orrery skills status"),
            ),
            Some(a) if !a.found(home) => fail_with(
                Exit::Usage,
                &style::Report::failure(format!("{} is not on this machine", a.title))
                    .note("install it and start it once, then run this again; or leave it out")
                    .step("see which are on this machine", "orrery skills status"),
            ),
            Some(a) => a,
        })
        .collect()
}

/// No terminal to ask at: refused with the flags that answer instead, never left waiting.
fn cannot_ask(command: &str) -> ! {
    fail_with(
        Exit::Usage,
        &style::Report::failure(format!(
            "`orrery skills {command}` asks which agents, and nobody can answer here"
        ))
        .step(
            "every agent CLI found",
            format!("orrery skills {command} --yes"),
        )
        .step(
            "only some",
            format!("orrery skills {command} --agent claude --agent codex"),
        ),
    )
}

/// One line typed at the terminal, trimmed.
fn ask(question: &str) -> String {
    eprint!("{question}");
    let _ = std::io::stderr().flush();
    let mut answer = String::new();
    let _ = std::io::stdin().read_line(&mut answer);
    answer.trim().to_owned()
}

/// Whether a person is there to answer.
fn can_ask(cli: &Cli) -> bool {
    !layers::wants_json(cli) && std::io::stdin().is_terminal() && std::io::stderr().is_terminal()
}

/// `orrery skills install`: Orrery's skill and marked block for each agent CLI (decision 0189).
fn install(cli: &Cli, ids: &[String], yes: bool) -> ! {
    let home = home();
    let found = agents::found(&home);
    let chosen = if !ids.is_empty() {
        named(ids, &home)
    } else if yes {
        found.clone()
    } else if !can_ask(cli) {
        cannot_ask("install")
    } else if found.is_empty() {
        found.clone()
    } else {
        eprintln!(
            "{}",
            style::strong("Install Orrery's skill for which agents?")
        );
        for (n, a) in found.iter().enumerate() {
            eprintln!("  {}  {}", style::id(&(n + 1).to_string()), a.title);
        }
        let which = ask("Enter for all, or their numbers (1 3): ");
        let picked: Vec<&'static agents::Agent> = if which.is_empty() {
            found.clone()
        } else {
            which
                .split(|c: char| c == ',' || c.is_whitespace())
                .filter(|s| !s.is_empty())
                .map(|s| {
                    s.parse::<usize>()
                        .ok()
                        .and_then(|n| n.checked_sub(1))
                        .and_then(|n| found.get(n).copied())
                        .unwrap_or_else(|| {
                            crate::exit::fail(
                                Exit::Usage,
                                format!("`{s}` is not one of the numbers shown; run this again"),
                            )
                        })
                })
                .collect()
        };
        let go = ask("Go on? [Y/n] ");
        if go.eq_ignore_ascii_case("n") || go.eq_ignore_ascii_case("no") {
            eprintln!("{}", style::quiet("nothing installed"));
            Exit::Ok.exit();
        }
        picked
    };
    if found.is_empty() {
        none_found(cli);
    }
    let code = run(
        cli,
        &places(&chosen, &home),
        agents::install_at,
        "installed",
    );
    // The answer is the setup (decision 0003): every agent found is "all", so one installed later is too.
    let config = config_file();
    let answer = if ids.is_empty() && chosen.len() == found.len() {
        SkillsInstall::All
    } else {
        match skills_install::read(&config) {
            Ok(Some(SkillsInstall::All)) => SkillsInstall::All,
            Ok(Some(SkillsInstall::Agents(mut have))) => {
                for a in &chosen {
                    if !have.iter().any(|h| h == a.id) {
                        have.push(a.id.to_owned());
                    }
                }
                SkillsInstall::Agents(have)
            }
            _ => SkillsInstall::Agents(chosen.iter().map(|a| a.id.to_owned()).collect()),
        }
    };
    write_answer(&config, &answer);
    code.exit()
}

/// `orrery skills update`: the current text where it is installed (decision 0189 §4), and in the accounts of an agent whose
/// usual folder has it.
fn update(cli: &Cli, ids: &[String]) -> ! {
    let home = home();
    let chosen: Vec<_> = if ids.is_empty() {
        let has = |p: &Place| agents::status_at(p).state != agents::State::NotInstalled;
        agents::found(&home)
            .into_iter()
            .flat_map(|a| {
                let all = places(&[a], &home);
                let usual = has(&all[0]);
                all.into_iter().filter(move |p| usual || has(p))
            })
            .collect()
    } else {
        places(&named(ids, &home), &home)
    };
    run(cli, &chosen, agents::install_at, "updated").exit()
}

/// `orrery skills uninstall`: exactly what `install` wrote, removed (decision 0189 §4).
fn uninstall(cli: &Cli, ids: &[String], yes: bool) -> ! {
    let home = home();
    let installed: Vec<_> = agents::found(&home)
        .into_iter()
        .filter(|a| {
            places(&[a], &home)
                .iter()
                .any(|p| agents::status_at(p).state != agents::State::NotInstalled)
        })
        .collect();
    let chosen = if !ids.is_empty() {
        named(ids, &home)
    } else if yes {
        installed.clone()
    } else if !can_ask(cli) {
        cannot_ask("uninstall")
    } else {
        if installed.is_empty() {
            eprintln!(
                "{}",
                style::quiet("Orrery's skill is not installed anywhere")
            );
            Exit::Ok.exit();
        }
        let titles: Vec<_> = installed.iter().map(|a| a.title).collect();
        let go = ask(&format!(
            "Remove Orrery's skill from {}? [y/N] ",
            titles.join(", ")
        ));
        if !(go.eq_ignore_ascii_case("y") || go.eq_ignore_ascii_case("yes")) {
            eprintln!("{}", style::quiet("nothing removed"));
            Exit::Ok.exit();
        }
        installed.clone()
    };
    let code = run(
        cli,
        &places(&chosen, &home),
        agents::uninstall_at,
        "removed",
    );
    let config = config_file();
    let answer = if ids.is_empty() {
        Some(SkillsInstall::Off)
    } else {
        let left = |have: Vec<String>| {
            SkillsInstall::Agents(
                have.into_iter()
                    .filter(|h| !chosen.iter().any(|a| a.id == h))
                    .collect(),
            )
        };
        match skills_install::read(&config) {
            Ok(Some(SkillsInstall::All)) => Some(left(
                agents::found(&home)
                    .iter()
                    .map(|a| a.id.to_owned())
                    .collect(),
            )),
            Ok(Some(SkillsInstall::Agents(have))) => Some(left(have)),
            _ => None,
        }
    };
    if let Some(answer) = answer {
        write_answer(&config, &answer);
    }
    code.exit()
}

/// `skills.install`, written; a failure is said and does not undo what was installed.
fn write_answer(config: &Path, answer: &SkillsInstall) {
    if let Err(why) = skills_install::write(config, answer) {
        style::Report::warning("`skills.install` was not saved")
            .note(why)
            .eprint();
    }
}

/// Nothing to install for: said, not failed.
fn none_found(cli: &Cli) -> ! {
    if !layers::wants_json(cli) {
        style::Report::warning("no agent CLI found on this machine")
            .note(format!(
                "Orrery writes its skill for: {}",
                agents::AGENTS
                    .iter()
                    .map(|a| a.title)
                    .collect::<Vec<_>>()
                    .join(", ")
            ))
            .eprint();
    }
    Exit::Ok.exit()
}

/// Run `act` in each place and say what it did: one JSON line each with `--json`.
fn run(
    cli: &Cli,
    chosen: &[Place],
    act: fn(&Place) -> Result<agents::Outcome, String>,
    done: &str,
) -> Exit {
    let json = layers::wants_json(cli);
    let mut code = Exit::Ok;
    for place in chosen {
        match act(place) {
            Ok(out) if json => println!("{}", serde_json::to_value(&out).unwrap_or_default()),
            Ok(out) => {
                let what = if out.changed.is_empty() {
                    style::quiet("already up to date")
                } else {
                    style::good(done)
                };
                println!("{}  {what}", style::id(&format!("{:<14}", place.title())));
                for path in &out.changed {
                    println!("  {}", style::path(&path.display().to_string()));
                }
                for kept in &out.kept {
                    style::Report::warning(kept.clone()).eprint();
                }
            }
            Err(why) => {
                code = Exit::Usage;
                if json {
                    let mut row = serde_json::json!({ "id": place.agent.id, "error": why });
                    if let Some(account) = &place.account {
                        row["account"] = serde_json::json!(account);
                    }
                    println!("{row}");
                }
                style::Report::failure(format!("{}: nothing changed", place.title()))
                    .note(why)
                    .eprint();
            }
        }
    }
    code
}

/// `orrery skills status`: each agent CLI's row (decision 0189 §7). `--json`: every known agent, found
/// or not, one line each. Then its accounts whose folder is there; a row that is wrong is said.
fn status(cli: &Cli) -> ! {
    let home = home();
    let accounts = accounts(&home);
    let rows: Vec<_> = agents::AGENTS
        .iter()
        .flat_map(|a| agents::places(a, &home, &accounts.rows))
        .map(|p| agents::status_at(&p))
        .collect();
    for (row, why) in &accounts.wrong {
        style::Report::warning(format!("the account `{}` is not used", row.name))
            .note(why.clone())
            .eprint();
    }
    if layers::wants_json(cli) {
        for row in &rows {
            println!("{}", serde_json::to_value(row).unwrap_or_default());
        }
        Exit::Ok.exit();
    }
    let found: Vec<_> = rows.iter().filter(|r| r.found).collect();
    if found.is_empty() {
        none_found(cli);
    }
    for row in found {
        let state = match row.state {
            agents::State::NotInstalled => style::quiet("not installed"),
            agents::State::Installed => style::good("installed"),
            agents::State::UpdateAvailable => style::caution("update available"),
            agents::State::Changed => style::caution("changed by you, kept"),
            agents::State::Damaged => style::bad("markers damaged"),
        };
        println!("{}  {state}", style::id(&format!("{:<14}", row.heading())));
        if let Some(problem) = &row.problem {
            println!("  {}", style::quiet(problem));
        }
    }
    Exit::Ok.exit()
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
            .step(
                "see which layers are in force",
                "orrery config explain skills",
            )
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
    println!(
        "{} {}",
        field("description"),
        style::quiet(&doc.description)
    );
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
pub fn discover_in(resolved: &orrery_config::ResolvedConfig) -> orrery_skills::discover::Found {
    orrery_skills::discover::from_manifest(&resolved.manifest, &settings(resolved))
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
                .note(e.to_string().lines().next().unwrap_or_default().to_owned())
                .eprint(),
        }
    }
    out
}

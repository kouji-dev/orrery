//! `orrery config explain` - which layer won, and where it is written.
//!
//! [`orrery_config::explain`] does the work; this prints it. The one thing the
//! command insists on is that the **shadowed** values are printed too, because
//! naming only the winner is how somebody spends an afternoon editing a file
//! that is not in force.
//!
//! Implementation plan: `harness/docs/plans/10-config-layers.md` task 7,
//! surfaced by `harness/docs/plans/17-cli.md` task 6.

use orrery_config::explain::Contribution;
use orrery_config::{Explanation, Fold};

use crate::args::{Cli, ConfigCommand, Layer};
use crate::cmd::layers;
use crate::exit::{Exit, fail, fail_with};
use crate::style::Report;

/// Dispatch a `config` subcommand.
pub fn dispatch(cli: &Cli, command: &ConfigCommand) -> ! {
    let key = match command {
        ConfigCommand::Explain { key } => key,
        ConfigCommand::Set { key, value, layer } => set(cli, key, Some(value), *layer),
        ConfigCommand::Unset { key, layer } => set(cli, key, None, *layer),
    };
    let resolved = layers::resolve(cli);
    let explanation = resolved.explain(key);

    if layers::wants_json(cli) {
        println!("{}", json(&explanation));
    } else {
        println!("{explanation}");
    }
    Exit::Ok.exit()
}

/// `config set` / `config unset`: edit one key in one layer's file.
///
/// The edited text is parsed the way the loader parses a layer before anything
/// is written, so a refusal leaves the file untouched.
fn set(cli: &Cli, key: &str, value: Option<&String>, layer: Layer) -> ! {
    let (file, proto_layer) = match layer {
        Layer::User => (
            orrery_config::layer::user_dir().map(|d| d.join(orrery_config::CONFIG_FILE)),
            orrery_proto::Layer::User,
        ),
        Layer::Workspace => {
            let root = cli.workspace.clone().unwrap_or_else(|| {
                std::env::current_dir()
                    .unwrap_or_else(|e| fail(Exit::Usage, format!("no workspace: {e}")))
            });
            (
                Some(orrery_config::ConfigPaths::for_workspace(root).workspace_file()),
                orrery_proto::Layer::Workspace,
            )
        }
    };
    let Some(file) = file else {
        fail(Exit::Kernel, "no home directory to keep the user config in");
    };
    if let (Some(value), Layer::Workspace) = (value, layer)
        && is_secret_key(key)
        && !value.trim().starts_with('$')
    {
        fail_with(
            Exit::Usage,
            &Report::failure(format!(
                "`{key}` is a secret and the workspace layer is committed with the repository"
            ))
            .step(
                "name an environment variable instead",
                format!("orrery config set {key} '$MY_KEY' --layer workspace"),
            )
            .step(
                "or keep the literal in your user layer",
                format!("orrery config set {key} <value>"),
            ),
        );
    }
    // Only the key typed is judged, so a file with two mistakes can be repaired.
    if let Some(why) = value.and_then(|v| orrery_config::keys::unwritable(key, v)) {
        fail(Exit::Usage, format!("nothing was written: {why}"));
    }
    let mut cfg = orrery_config::UserConfig::open(&file).unwrap_or_else(|e| fail(Exit::Usage, e));
    let shown = file.display();
    match value {
        Some(value) => {
            cfg.set_key(key, value)
                .and_then(|()| cfg.check(proto_layer))
                .unwrap_or_else(|e| fail(Exit::Usage, e));
            cfg.save().unwrap_or_else(|e| fail(Exit::Kernel, e));
            let written = cfg.get_key(key).unwrap_or_default();
            let shown_value = if is_secret_key(key) && !written.starts_with("\"$") {
                "<secret>".to_owned()
            } else {
                written
            };
            println!("{key} = {shown_value}  ({shown})");
        }
        None => {
            let removed = cfg.unset_key(key).unwrap_or_else(|e| fail(Exit::Usage, e));
            if removed {
                cfg.save().unwrap_or_else(|e| fail(Exit::Kernel, e));
                println!("{key} removed  ({shown})");
            } else {
                println!("{key} was not set in {shown}");
            }
        }
    }
    println!(
        "{}",
        crate::style::quiet(&format!(
            "see what is in force: orrery config explain {key}"
        ))
    );
    Exit::Ok.exit()
}

/// Whether a key holds a credential, by the last word of its name.
fn is_secret_key(key: &str) -> bool {
    let last = key
        .rsplit('.')
        .next()
        .unwrap_or(key)
        .to_ascii_lowercase()
        .replace(['_', '-'], "");
    ["apikey", "token", "secret", "password", "credential"]
        .iter()
        .any(|w| last.ends_with(w))
        || last == "key"
}

fn contribution(c: &Contribution) -> serde_json::Value {
    serde_json::json!({
        // The key this one was read from: a table answers with its leaves, and
        // they are not all the key that was typed.
        "from": c.from,
        "value": serde_json::to_value(&c.value).unwrap_or(serde_json::Value::Null),
        "layer": format!("{:?}", c.origin.layer).to_lowercase(),
        "file": c.origin.file.display().to_string(),
        "line": c.origin.line,
        "in_force": c.in_force,
    })
}

/// One object on one line: the key, how it folds, the winner and everything it
/// beat. A key nobody set is not an error — it is an empty `contributions` and
/// a null `winner`.
fn json(explanation: &Explanation) -> serde_json::Value {
    serde_json::json!({
        "key": explanation.key,
        "resolved_from": explanation.resolved_from,
        "fold": match explanation.fold {
            Fold::Union => "union",
            Fold::Override => "override",
        },
        "winner": explanation.winner().map(contribution),
        "contributions": explanation
            .contributions
            .iter()
            .map(contribution)
            .collect::<Vec<_>>(),
        "unused": explanation.unused,
    })
}

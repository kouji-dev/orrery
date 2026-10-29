//! `orrery models` — every model the configured providers serve, in one list.
//!
//! # One list, not one per provider
//!
//! The question a person has is "what can I run", and the answer spans
//! providers: the model on this laptop and the hosted one are two rows of the
//! same list. That is also what the interactive client's `/model` shows, and
//! both read [`orrery_harness::models::list`], so the two cannot disagree.
//!
//! # Configured, not linked
//!
//! `orrery providers` answers "what can this build talk to". This answers
//! "what have I set up, and what does each of those serve right now" — which
//! means asking each one, concurrently, under a timeout. A provider that is
//! down is a row that says so, never a failure of the whole command.

use crate::args::{Cli, ModelsCommand};
use crate::exit::Exit;
use crate::style;
use orrery_harness::models::{self, Listed, Listing};

/// List them, or add one.
pub fn dispatch(cli: &Cli, command: Option<&ModelsCommand>) -> ! {
    let resolved = crate::cmd::layers::resolve(cli);
    crate::cmd::load_providers(cli, &resolved);
    let profile = resolved.profile.name.clone();
    let configured = orrery_harness::configured_providers(&resolved.values, &profile);
    if let Some(ModelsCommand::Add {
        provider,
        model,
        use_it,
    }) = command
    {
        add(provider, model, *use_it, &configured);
    }
    let saved = orrery_harness::saved_models(&resolved.values, &profile);
    let active = crate::cmd::active_choice(&resolved.values, &profile);
    let json = crate::cmd::layers::wants_json(cli);

    if configured.is_empty() {
        if json {
            Exit::Ok.exit();
        }
        style::Report::failure("no provider is set up yet")
            .step(
                "set one up",
                "orrery providers add <kind>   (or /providers in a session)",
            )
            .step("or name one for a run", "orrery --provider <id>:<model>")
            .step("see what this build has", "orrery providers")
            .eprint();
        Exit::Usage.exit();
    }

    let state_dir = crate::cmd::session::state_dir(cli);
    let rows = crate::cmd::session::runtime().block_on(models::list(
        &configured,
        &saved,
        &state_dir,
        models::DEFAULT_TIMEOUT,
    ));
    let is_active = |id: &str, model: &str| {
        active
            .as_ref()
            .is_some_and(|(a, m)| a == id && m.as_deref() == Some(model))
    };

    if json {
        for row in &rows {
            let offered = row.offered();
            for model in &offered {
                println!(
                    "{}",
                    serde_json::json!({
                        "provider": row.id,
                        "model": model.id,
                        "label": model.label,
                        "active": is_active(&row.id, &model.id),
                    })
                );
            }
            let note = match &row.listed {
                Listed::Models(_) => None,
                Listed::CannotList => Some("cannot list its models".to_owned()),
                Listed::Failed(why) => Some(why.clone()),
                Listed::Refused(why) => Some(format!("refused the key: {why}")),
            };
            if let Some(note) = note {
                println!(
                    "{}",
                    serde_json::json!({ "provider": row.id, "model": null, "note": note })
                );
            }
        }
        Exit::Ok.exit();
    }

    // Padded on the UNPAINTED text: escape bytes have no width on screen.
    let id_width = rows.iter().map(|r| r.id.len()).max().unwrap_or(0).max(8);
    let model_width = rows
        .iter()
        .flat_map(Listing::offered)
        .map(|m| m.id.len())
        .max()
        .unwrap_or(0)
        .max(5);
    println!(
        "{}  {}",
        style::strong(&format!("{:<id_width$}", "PROVIDER")),
        style::strong("MODEL")
    );
    for row in &rows {
        for model in row.offered() {
            let marker = if is_active(&row.id, &model.id) {
                style::good("in use")
            } else {
                String::new()
            };
            println!(
                "{}  {:<model_width$}  {marker}",
                style::id(&format!("{:<id_width$}", row.id)),
                model.id,
            );
        }
        match &row.listed {
            Listed::Models(_) => {}
            Listed::CannotList => println!(
                "{}  {}",
                style::id(&format!("{:<id_width$}", row.id)),
                style::quiet("cannot list its models; name one with `model =`"),
            ),
            Listed::Failed(why) => println!(
                "{}  {}",
                style::id(&format!("{:<id_width$}", row.id)),
                style::caution(&format!("could not ask: {why}")),
            ),
            Listed::Refused(why) => println!(
                "{}  {}",
                style::id(&format!("{:<id_width$}", row.id)),
                style::caution(&format!(
                    "refused the key: {why} (run `orrery providers add {} --api-key <KEY|$VAR>`)",
                    row.id
                )),
            ),
        }
    }
    Exit::Ok.exit()
}

/// `orrery models add`: the model id goes into the provider's `models` in the
/// user's config, the same list `/model`'s "add a model" writes.
fn add(
    provider: &str,
    model: &str,
    use_it: bool,
    configured: &[(String, orrery_ext_api::def::ProviderSettings)],
) -> ! {
    if !configured.iter().any(|(id, _)| id == provider) {
        style::Report::failure(format!("`{provider}` is not set up"))
            .step(
                "set it up",
                format!(
                    "orrery providers add {provider}   (or /providers {provider} in a session)"
                ),
            )
            .step("see what is set up", "orrery models")
            .eprint();
        Exit::Usage.exit();
    }
    let model = model.trim();
    if model.is_empty() || model.contains(char::is_whitespace) {
        style::Report::failure(format!("`{model}` is not a model id"))
            .step(
                "name it as the provider does",
                format!("orrery models add {provider} <model>"),
            )
            .eprint();
        Exit::Usage.exit();
    }
    let path = orrery_config::layer::user_dir().map(|d| d.join(orrery_config::CONFIG_FILE));
    let Some(path) = path else {
        style::Report::failure("no home directory to keep the user config in").eprint();
        Exit::Kernel.exit();
    };
    let mut user = match orrery_config::UserConfig::open(&path) {
        Ok(user) => user.tagged(orrery_config::journal::FLOW),
        Err(e) => {
            style::Report::failure(e.to_string()).eprint();
            Exit::Kernel.exit();
        }
    };
    let added = user.add_model(provider, model);
    if use_it {
        user.set_active(provider, Some(model));
    }
    if let Err(e) = user.save() {
        style::Report::failure(e.to_string()).eprint();
        Exit::Kernel.exit();
    }
    let what = if added { "added" } else { "already there" };
    let using = if use_it { " · in use" } else { "" };
    println!(
        "{} {provider} · {model}{using}  {}",
        style::good(what),
        style::quiet(&format!("saved to {}", path.display()))
    );
    Exit::Ok.exit()
}

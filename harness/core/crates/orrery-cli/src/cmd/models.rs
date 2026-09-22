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

use crate::args::Cli;
use crate::exit::Exit;
use crate::style;
use orrery_harness::models::{self, Listed, Listing};

/// List them.
pub fn dispatch(cli: &Cli) -> ! {
    let resolved = crate::cmd::layers::resolve(cli);
    let profile = resolved.profile.name.clone();
    let configured = orrery_harness::configured_providers(&resolved.values, &profile);
    let active = crate::cmd::active_choice(&resolved.values, &profile);
    let json = crate::cmd::layers::wants_json(cli);

    if configured.is_empty() {
        if json {
            Exit::Ok.exit();
        }
        style::Report::failure("no provider is set up yet")
            .step("set one up", "orrery   then type /login")
            .step("or name one for a run", "orrery --provider <id>:<model>")
            .step("see what this build has", "orrery providers")
            .eprint();
        Exit::Usage.exit();
    }

    let state_dir = crate::cmd::session::state_dir(cli);
    let rows = crate::cmd::session::runtime().block_on(models::list(
        &configured,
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
                    "refused the key: {why} (`orrery auth login {}`)",
                    row.id
                )),
            ),
        }
    }
    Exit::Ok.exit()
}

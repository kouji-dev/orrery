//! `orrery providers` — what this binary can talk to.
//!
//! # Why this is a command and not a trick
//!
//! The answer existed only as `orrery --provider ? run -p x`: name something
//! that is not a provider, read the refusal. That works, and nobody discovers
//! it. It is also a strange thing to put in `--help`, which is where a person
//! looks first — "pass a deliberately wrong value to a flag" is a workaround
//! being documented as a feature.
//!
//! The question behind it is one people really ask, and it cost time in this
//! repository before there was any way to answer it: the providers are behind
//! cargo features and off by default, so two binaries that look identical
//! differ in what they can reach, and the failure arrives hours later as
//! `this build has no `gemini` provider`.
//!
//! # What a row says
//!
//! The id you type, the form it takes, whether it needs a credential and
//! whether it *has* one, and where it goes by default. That last pair is the
//! point: `ollama` and `gemini` are the same wire protocol, and the honest
//! difference between them is the endpoint and the key.
//!
//! Implementation plan: `harness/docs/plans/19-extension-seams.md`, task B4.

use crate::args::Cli;
use crate::exit::Exit;
use crate::style;

/// List them.
pub fn dispatch(cli: &Cli) -> ! {
    let defs = orrery_harness::features::providers();

    if crate::cmd::layers::wants_json(cli) {
        for def in &defs {
            println!(
                "{}",
                serde_json::json!({
                    "id": def.id,
                    "label": def.label,
                    "grant": def.grant,
                    "signs_in": def.auth.is_some(),
                    "reads": def.vars.iter().map(|v| v.name).collect::<Vec<_>>(),
                })
            );
        }
        Exit::Ok.exit();
    }

    if defs.is_empty() {
        style::Report::failure("this build has no providers at all")
            .step(
                "add some",
                "cargo build -p orrery-cli --features <provider>",
            )
            .note("not even the fixture: that is a build with no provider feature on")
            .eprint();
        Exit::Usage.exit();
    }

    // Padded on the UNPAINTED text. Escape bytes have length in a `String` and
    // no width on screen, so padding the painted form indents every row by the
    // length of its own colour codes.
    let id_width = defs.iter().map(|d| d.id.len()).max().unwrap_or(0).max(8);
    let grant_width = defs
        .iter()
        .map(|d| d.grant.len())
        .max()
        .unwrap_or(0)
        .max(5);

    println!(
        "{}  {}  {}  {}",
        style::strong(&format!("{:<id_width$}", "PROVIDER")),
        style::strong(&format!("{:<grant_width$}", "GRANT")),
        style::strong(&format!("{:<9}", "KEY")),
        style::strong("WHAT IT IS")
    );

    for def in &defs {
        // Three states, not two. "needs one and has one" and "needs one and has
        // none" are the difference between a turn that runs and a turn that
        // refuses, and "wants none" is neither of those — it is a model on this
        // machine that never asked.
        let key = match (def.auth.is_some(), holds_a_key(def)) {
            (false, _) => style::quiet(&format!("{:<9}", "none")),
            (true, true) => style::good(&format!("{:<9}", "set")),
            (true, false) => style::caution(&format!("{:<9}", "missing")),
        };
        println!(
            "{}  {}  {key}  {}",
            style::id(&format!("{:<id_width$}", def.id)),
            style::quiet(&format!("{:<grant_width$}", def.grant)),
            style::quiet(&def.label)
        );
    }

    // The variables are the half a person cannot guess, and the half that made
    // a key in `GOOGLE_APPLICATION_CREDENTIALS` unreachable before providers
    // declared their own.
    let reading: Vec<&orrery_ext_api::def::ProviderDef> =
        defs.iter().filter(|d| !d.vars.is_empty()).collect();
    if !reading.is_empty() {
        println!();
        println!("{}", style::strong("READS FROM THE ENVIRONMENT"));
        for def in reading {
            let names: Vec<String> = def.vars.iter().map(|v| style::command(v.name)).collect();
            println!(
                "  {}  {}",
                style::id(&format!("{:<id_width$}", def.id)),
                names.join(style::quiet(", ").as_str())
            );
        }
    }

    Exit::Ok.exit()
}

/// Whether a credential is actually present for this provider.
///
/// Answered without a network call and without a login: the question is "is
/// there a key", not "is the key good". Saying `set` for something that will be
/// rejected is still more honest than saying nothing, and finding out for real
/// costs a request somebody pays for.
fn holds_a_key(def: &orrery_ext_api::def::ProviderDef) -> bool {
    def.vars
        .iter()
        .any(|v| std::env::var(v.name).is_ok_and(|value| !value.trim().is_empty()))
}

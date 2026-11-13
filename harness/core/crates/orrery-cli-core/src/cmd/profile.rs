//! `orrery profile list | show <name>`: the profiles the layers define
//! (decision 0060). `default` is always there; `[profile.default]` gives it
//! content. `/profile` is the same in the interactive client, and writing
//! `[profile.<name>]` by hand does the same thing (decision 0003).

use orrery_config::profile::{self, Profile};

use crate::args::{Cli, ProfileCommand};
use crate::cmd::layers;
use crate::exit::{Exit, fail};
use crate::style;

/// Dispatch a `profile` subcommand.
pub fn dispatch(cli: &Cli, command: &ProfileCommand) -> ! {
    let resolved = layers::resolve(cli);
    let json = layers::wants_json(cli);
    match command {
        ProfileCommand::List => {
            for name in profile::names(&resolved.values) {
                let p = profile::select(&resolved.values, Some(&name))
                    .unwrap_or_else(|e| fail(Exit::Usage, e));
                // The one a run without `--profile` gets (decision 0061 §3).
                let in_use = p.name == resolved.profile.name;
                if json {
                    let mut row = profile_json(&p);
                    row["inUse"] = in_use.into();
                    println!("{row}");
                } else {
                    let mark = if in_use {
                        style::quiet(" (in use)")
                    } else {
                        String::new()
                    };
                    println!("{}{mark}  {}", style::id(&p.name), summary(&p));
                }
            }
        }
        ProfileCommand::Show { name } => {
            let p = profile::select(&resolved.values, Some(name))
                .unwrap_or_else(|e| fail(Exit::Usage, e));
            if json {
                println!("{}", profile_json(&p));
            } else {
                println!("{}", style::id(&p.name));
                println!("  model       {}", p.model.as_deref().unwrap_or("-"));
                println!("  extensions  {}", dash(&p.extensions.join(", ")));
                println!("  skills      {}", dash(&p.skills.join(", ")));
                let env: Vec<String> = env_shown(&p)
                    .into_iter()
                    .map(|(k, v)| format!("{k}={v}"))
                    .collect();
                println!("  env         {}", dash(&env.join(", ")));
            }
        }
    }
    Exit::Ok.exit()
}

fn dash(s: &str) -> &str {
    if s.is_empty() { "-" } else { s }
}

fn summary(p: &Profile) -> String {
    if p.model.is_none() && p.extensions.is_empty() && p.skills.is_empty() && p.env.is_empty() {
        return style::quiet("empty");
    }
    format!(
        "{} · {} extension(s) · {} skill(s) · {} env",
        p.model.as_deref().unwrap_or("model as configured"),
        p.extensions.len(),
        p.skills.len(),
        p.env.len()
    )
}

/// The env as it may be printed: a `$VAR` as written, a literal masked.
fn env_shown(p: &Profile) -> Vec<(String, String)> {
    p.env
        .iter()
        .map(|(k, v)| {
            let shown = if profile::reference(v).is_some() {
                v.clone()
            } else {
                "••••".to_owned()
            };
            (k.clone(), shown)
        })
        .collect()
}

fn profile_json(p: &Profile) -> serde_json::Value {
    serde_json::json!({
        "name": p.name,
        "model": p.model,
        "extensions": p.extensions,
        "skills": p.skills,
        "env": env_shown(p)
            .into_iter()
            .map(|(k, v)| (k, serde_json::Value::String(v)))
            .collect::<serde_json::Map<_, _>>(),
    })
}

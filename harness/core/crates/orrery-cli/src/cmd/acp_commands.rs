//! The harness's own commands in an editor (plan 51 A2): `/model`,
//! `/providers`, `/extensions` and each skill by its name, as the terminal
//! offers them. An editor draws none of Orrery's screens, so what a screen
//! asks is asked with the editor's own forms (ACP `elicitation/create`) by
//! `orrery acp`, and what it changes is done by the same `orrery` commands a
//! terminal runs (`orrery install`, `orrery providers add`), so it is written
//! where they write it (decision 0003).

use std::path::Path;

use agent_client_protocol::v1::schema::{
    AvailableCommand, AvailableCommandInput, ElicitationSchema, EnumOption,
    MultiSelectPropertySchema, StringPropertySchema, UnstructuredCommandInput,
};
use orrery_config::edit::UserConfig;
use serde_json::Value;

/// One extension in the list (`orrery ext browse --json`).
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Listed {
    pub id: String,
    pub name: String,
    pub description: String,
    pub kinds: Vec<String>,
    pub installed: bool,
}

/// The list `orrery ext browse --json` printed.
pub(crate) fn catalog_of(json: &str) -> Vec<Listed> {
    let Some(start) = json.find('{') else {
        return Vec::new();
    };
    let Ok(doc) = serde_json::from_str::<Value>(&json[start..]) else {
        return Vec::new();
    };
    doc["extensions"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|e| {
            Some(Listed {
                id: e["id"].as_str()?.to_owned(),
                name: e["name"].as_str().unwrap_or_default().to_owned(),
                description: e["description"].as_str().unwrap_or_default().to_owned(),
                kinds: e["kinds"]
                    .as_array()
                    .into_iter()
                    .flatten()
                    .filter_map(|k| k.as_str().map(str::to_owned))
                    .collect(),
                installed: e["installed"].as_bool().unwrap_or(false),
            })
        })
        .collect()
}

/// The `/` menu: the harness's commands that work here, then each skill
/// by its name (`/readme-summary`), as the terminal lists them.
pub(crate) fn offered(skills: &[(String, String)]) -> Vec<AvailableCommand> {
    let command = |name: &str, about: &str, hint: Option<&str>| {
        let c = AvailableCommand::new(name, about);
        match hint {
            Some(h) => c.input(AvailableCommandInput::Unstructured(
                UnstructuredCommandInput::new(h),
            )),
            None => c,
        }
    };
    let mut out = vec![
        command(
            "model",
            "Pick the provider and model the next message goes to",
            None,
        ),
        command(
            "providers",
            "Set up a provider: its key and its model",
            Some("[add <kind> [key=value…] | set <id> <key> <value>]"),
        ),
        command(
            "extensions",
            "See the extensions; install one from the list, or turn one off",
            Some("[install <id>… | enable <id> | disable <id>]"),
        ),
    ];
    out.extend(
        skills
            .iter()
            // `/mods:create` runs it (decision 0130): offered once, by that name.
            .filter(|(name, _)| name != "create-mod")
            .map(|(name, about)| command(name, about, Some("[what it should work on]"))),
    );
    out
}

/// Whether `name` is one of the commands answered here (a skill is not).
pub(crate) fn is_ours(name: &str) -> bool {
    matches!(name, "model" | "providers" | "extensions")
}

/// The form `/providers` shows: which provider, its key, its model. The
/// providers are the installed extensions that provide one, read again after
/// each install: none installed, no form.
pub(crate) fn provider_form(catalog: &[Listed]) -> Option<ElicitationSchema> {
    let kinds: Vec<EnumOption> = catalog
        .iter()
        .filter(|e| e.installed && e.kinds.iter().any(|k| k == "provider") && e.id != "fixture")
        .map(|e| EnumOption::new(e.id.clone(), e.name.clone()).description(e.description.clone()))
        .collect();
    if kinds.is_empty() {
        return None;
    }
    Some(ElicitationSchema::new()
        .property(
            "kind",
            StringPropertySchema::new().title("Provider").one_of(kinds),
            true,
        )
        .property(
            "apiKey",
            StringPropertySchema::new().title("API key").description(
                "The key, or the name of a variable that holds it, such as $ANTHROPIC_API_KEY. Saved in your Orrery config, never in this chat. Empty for a provider with no key.",
            ),
            false,
        )
        .property(
            "model",
            StringPropertySchema::new()
                .title("Model")
                .description("Its model id, such as claude-haiku-4-5. Empty for its default."),
            false,
        ))
}

/// The form `/extensions` shows: the extensions from the list to install,
/// several at once.
pub(crate) fn install_form(catalog: &[Listed]) -> Option<ElicitationSchema> {
    let choices: Vec<EnumOption> = catalog
        .iter()
        .filter(|e| !e.installed)
        .map(|e| {
            EnumOption::new(e.id.clone(), e.name.clone())
                .description(with_kinds(&e.description, &e.kinds))
        })
        .collect();
    if choices.is_empty() {
        return None;
    }
    Some(
        ElicitationSchema::new()
            .description("You see what each one asks for before anything is installed.")
            .property(
                "ids",
                MultiSelectPropertySchema::titled(choices).title("Extensions"),
                true,
            ),
    )
}

/// What a batch install says when it ends: what was installed, what failed
/// and why, what was declined. Every extension is in one of the three.
pub(crate) fn install_report(
    items: &[crate::ext_view::act::Item],
    name_of: impl Fn(&str) -> String,
) -> String {
    use crate::ext_view::act::DECLINED;
    let names = |keep: &dyn Fn(&crate::ext_view::act::Item) -> bool| -> Vec<String> {
        items
            .iter()
            .filter(|i| keep(i))
            .map(|i| name_of(&i.id))
            .collect()
    };
    let done = names(&|i| i.state == "done");
    let declined = names(&|i| i.fix.as_deref() == Some(DECLINED));
    let failed: Vec<String> = items
        .iter()
        .filter(|i| i.state == "failed" && i.fix.as_deref() != Some(DECLINED))
        .map(|i| {
            format!(
                "- {}: {}",
                name_of(&i.id),
                i.fix.as_deref().unwrap_or("failed")
            )
        })
        .collect();
    let mut out = match done.as_slice() {
        [] => "Nothing installed.".to_owned(),
        [one] => format!("Installed {one}. A new thread uses it."),
        many => format!("Installed {}. A new thread uses them.", many.join(", ")),
    };
    if !declined.is_empty() {
        out.push_str(&format!(
            " Not installed, as you chose: {}.",
            declined.join(", ")
        ));
    }
    if !failed.is_empty() {
        out.push_str("\n\n**Failed**\n");
        out.push_str(&failed.join("\n"));
    }
    out
}

/// ` (provider, tools)`, or nothing for an extension with no kind.
pub(crate) fn kinds_of(kinds: &[String]) -> String {
    if kinds.is_empty() {
        String::new()
    } else {
        format!(" ({})", kinds.join(", "))
    }
}

/// A description, then its kinds when it has any.
pub(crate) fn with_kinds(description: &str, kinds: &[String]) -> String {
    format!("{description}{}", kinds_of(kinds))
}

/// The extensions, as text for the thread: the installed ones with their
/// state, then the ones the list has to install.
pub(crate) fn installed_text(catalog: &[Listed], attached: &[(String, String)]) -> String {
    let mut out = String::from(
        "**Installed**
",
    );
    for e in catalog.iter().filter(|e| e.installed) {
        let state = attached
            .iter()
            .find(|(id, _)| *id == e.id)
            .map_or("installed", |(_, s)| s.as_str());
        out.push_str(&format!(
            "
- `{}` {}{}: {state}",
            e.id,
            e.name,
            kinds_of(&e.kinds)
        ));
    }
    let available: Vec<&Listed> = catalog.iter().filter(|e| !e.installed).collect();
    if !available.is_empty() {
        out.push_str(
            "

**Available to install**
",
        );
        for e in available {
            out.push_str(&format!(
                "
- `{}` {}{}: {}",
                e.id,
                e.name,
                kinds_of(&e.kinds),
                e.description
            ));
        }
        out.push_str(
            "

Install one from the Extensions menu by the model, or `/extensions install <id> [<id>…]`.",
        );
    }
    out
}

/// `orrery providers add` for what the form answered: its arguments, and
/// the key for stdin (never on the command line).
pub(crate) fn provider_args(
    kind: &str,
    key: Option<&str>,
    model: Option<&str>,
) -> (Vec<String>, Option<String>) {
    let mut args = vec!["providers".to_owned(), "add".to_owned(), kind.to_owned()];
    let mut stdin = None;
    match key.map(str::trim).filter(|k| !k.is_empty()) {
        Some(reference) if reference.starts_with('$') => {
            args.extend(["--api-key".to_owned(), reference.to_owned()]);
        }
        Some(literal) => {
            args.push("--api-key-stdin".to_owned());
            stdin = Some(literal.to_owned());
        }
        None => {}
    }
    if let Some(model) = model.map(str::trim).filter(|m| !m.is_empty()) {
        args.extend(["--model".to_owned(), model.to_owned()]);
    }
    args.push("--use".to_owned());
    (args, stdin)
}

/// Run `orrery <args>` (this program), its key on stdin: what it printed,
/// and whether it worked. The same home (`ORRERY_HOME`) and folder.
pub(crate) fn orrery(args: &[String], stdin: Option<&str>, cwd: &Path) -> (bool, String) {
    use std::io::Write as _;
    let Ok(exe) = std::env::current_exe() else {
        return (false, "Orrery could not find its own program".to_owned());
    };
    let child = std::process::Command::new(exe)
        .args(args)
        .current_dir(cwd)
        .env("NO_COLOR", "1")
        .stdin(std::process::Stdio::piped())
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::piped())
        .spawn();
    let mut child = match child {
        Ok(c) => c,
        Err(e) => return (false, format!("could not run orrery: {e}")),
    };
    if let (Some(text), Some(mut pipe)) = (stdin, child.stdin.take()) {
        let _ = pipe.write_all(text.as_bytes());
    }
    match child.wait_with_output() {
        Ok(out) => {
            let mut text = String::from_utf8_lossy(&out.stdout).into_owned();
            text.push_str(&String::from_utf8_lossy(&out.stderr));
            (out.status.success(), text.trim().to_owned())
        }
        Err(e) => (false, e.to_string()),
    }
}

/// `/extensions enable|disable <id>`: the key `orrery remove` writes.
pub(crate) fn turn(config: Option<&Path>, id: &str, on: bool) -> String {
    let attempt = || -> Result<(), String> {
        let file = config.ok_or("Orrery has no user folder here: set `ORRERY_HOME`.")?;
        let mut user = UserConfig::open(file).map_err(|e| e.to_string())?;
        user.set_key(
            &format!("extensions.{id}.enabled"),
            if on { "true" } else { "false" },
        )
        .map_err(|e| e.to_string())?;
        user.save().map_err(|e| e.to_string())
    };
    match attempt() {
        Ok(()) => format!(
            "`{id}` is turned {}: `[extensions.{id}] enabled = {on}` in your config. It takes effect in the next thread.",
            if on { "on" } else { "off" }
        ),
        Err(e) => format!("`{id}` was not changed: {e}"),
    }
}

/// A literal secret typed in a chat stays in the editor's history: only a
/// reference to the environment is taken there (the form takes either).
pub(crate) fn secret_typed(key: &str, value: &str) -> bool {
    let key = key.to_ascii_lowercase();
    (key.contains("key") || key.contains("token") || key.contains("secret"))
        && !value.starts_with('$')
}

#[cfg(test)]
mod tests {
    use super::*;

    const BROWSE: &str = r#"orrery: this workspace is not trusted
{"list":{},"extensions":[
 {"id":"anthropic","name":"Anthropic","description":"Claude models.","kinds":["provider"],"installed":false},
 {"id":"git","name":"Git","description":"Git tools.","kinds":["tools"],"installed":true},
 {"id":"fixture","name":"Fixture provider","description":"Replays.","kinds":["provider"],"installed":true}]}"#;

    #[test]
    fn a_batch_says_what_it_installed_what_failed_and_why() {
        use crate::ext_view::act::{DECLINED, Item};
        let item = |id: &str, state: &'static str, fix: Option<&str>| Item {
            id: id.into(),
            step: "install",
            state,
            fix: fix.map(str::to_owned),
        };
        let said = install_report(
            &[
                item("lsp", "done", None),
                item(
                    "graders",
                    "failed",
                    Some("no such release; `orrery install graders` says more"),
                ),
                item("vllm", "failed", Some(DECLINED)),
                item("git", "done", None),
            ],
            |id| id.to_uppercase(),
        );
        assert!(
            said.starts_with("Installed LSP, GIT. A new thread uses them."),
            "{said}"
        );
        assert!(said.contains("as you chose: VLLM."), "{said}");
        assert!(said.contains("- GRADERS: no such release"), "{said}");
        assert_eq!(
            install_report(&[item("lsp", "failed", Some(DECLINED))], str::to_owned),
            "Nothing installed. Not installed, as you chose: lsp."
        );
    }

    #[test]
    fn the_list_and_its_forms() {
        let catalog = catalog_of(BROWSE);
        assert_eq!(catalog.len(), 3);
        let form = serde_json::to_value(install_form(&catalog).expect("one to install")).unwrap();
        assert_eq!(
            form["properties"]["ids"]["items"]["anyOf"][0]["const"], "anthropic",
            "{form}"
        );
        // Only installed providers, the fixture left out: none here yet.
        assert!(provider_form(&catalog).is_none());
        let mut installed = catalog.clone();
        installed[0].installed = true;
        let providers = serde_json::to_value(provider_form(&installed).unwrap()).unwrap();
        let kinds = providers["properties"]["kind"]["oneOf"].as_array().unwrap();
        assert_eq!(kinds.len(), 1, "anthropic, once installed: {providers}");
        let text = installed_text(&catalog, &[]);
        assert!(text.contains("`git` Git (tools): installed"), "{text}");
        assert!(
            text.contains("**Available to install**") && text.contains("`anthropic` Anthropic"),
            "{text}"
        );
    }

    #[test]
    fn skills_are_commands_by_their_name() {
        let menu = offered(&[
            ("readme-summary".into(), "Summarise".into()),
            // Offered as `/mods:create` instead, not twice.
            ("create-mod".into(), "Make a mod".into()),
        ]);
        let names: Vec<&str> = menu.iter().map(|c| c.name.as_str()).collect();
        assert_eq!(
            names,
            ["model", "providers", "extensions", "readme-summary"]
        );
        assert!(!is_ours("readme-summary"));
    }

    #[test]
    fn a_key_goes_on_stdin_and_a_reference_on_the_line() {
        let (args, stdin) = provider_args("anthropic", Some("sk-1"), Some("claude-haiku-4-5"));
        assert!(args.contains(&"--api-key-stdin".to_owned()) && !args.contains(&"sk-1".to_owned()));
        assert_eq!(stdin.as_deref(), Some("sk-1"));
        let (args, stdin) = provider_args("anthropic", Some("$ANTHROPIC_API_KEY"), None);
        assert!(args.contains(&"$ANTHROPIC_API_KEY".to_owned()) && stdin.is_none());
        assert!(secret_typed("apiKey", "sk-1") && !secret_typed("apiKey", "$K"));
    }
}

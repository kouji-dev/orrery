//! `/providers [name]`: the one place a provider is set up, changed or
//! removed (decision 0003).
//!
//! # What it shows
//!
//! A list of every provider kind this build has and every setup the layers
//! configure — `gemini ✓ set up · 3 models`, `ollama · not set up`,
//! `openai-compat · 2 setups` — and, for the one picked, its page: the key,
//! the endpoint, the models, the settings it declares, signing in again or
//! out, removing it, using it. Orrery's own providers that are not installed
//! are rows too (`ollama · not installed`, from the extension list): picking
//! one installs it as `/extensions` does, one consent, attaches it as
//! `/extensions reload` does, then sets it up.
//!
//! # Steps come from the provider
//!
//! Setting one up asks only what its [`ProviderDef`] declares: a name when it
//! may be set up more than once, an endpoint when it has none of its own, a
//! sign-in method when it has several, a key when it takes one, and a model.
//! Each question carries its step as a title — "Set up Gemini · step 2 of 3"
//! — which a drawing client shows above the input.
//!
//! # Everything lands in the configuration
//!
//! A key is written as typed — the key, or `$VAR` — to `apiKey` in the user
//! layer, beside `kind`, `baseUrl`, `model` and the declared settings. Nothing
//! is written until the key has been checked by listing the provider's models,
//! and nothing but an OAuth sign-in goes anywhere else. Hand-writing the same
//! table does the same thing; `tests/providers.rs` holds both routes to it.

use std::collections::BTreeMap;

use orrery_ext_api::def::{Endpoint, ProviderDef, ProviderSettings};
use orrery_harness::ProviderChoice;
use orrery_harness::instance::KeyRef;
use orrery_harness::models::{self, Listed, Listing};
use orrery_proto::{Choice, Field, FieldKind, Surface, SurfaceKind, TextStyle};
use orrery_provider::{AuthMethod, AuthState, ProviderError};

use super::{FlowError, Flows, HubCtx, text_of, titled};
use crate::cmd::providers::{
    self as p, Configured, FIXTURE, KeyFrom, Written, count, is_name, is_url, models_of,
    short_label,
};

/// The models added to each setup by hand, by setup name.
type Saved = BTreeMap<String, Vec<String>>;

/// A choice's value: open this setup's page. The list's values are plain
/// words so a script can answer it: `open:<name>`, `new:<kind>`,
/// `kind:<kind>`, `done`.
const OPEN: &str = "open:";
/// A choice's value: set this provider kind up.
const NEW: &str = "new:";
/// A choice's value: the setups of a kind that may have several.
const KIND: &str = "kind:";
/// A choice's value: install one of Orrery's own providers, then set it up.
const INSTALL: &str = "install:";
/// A choice's value: close the list.
const DONE: &str = "done";
/// A choice's value: type a model id rather than pick one.
const TYPE_MODEL: &str = "\u{0}type";

/// Where a setup stands: "Set up Gemini · step 2 of 3".
struct Steps {
    label: String,
    total: usize,
    at: usize,
}

impl Steps {
    fn next(&mut self) -> String {
        self.at += 1;
        format!("Set up {} · step {} of {}", self.label, self.at, self.total)
    }
}

/// Every provider kind a person may set up: the fixture replays a file and
/// is a testing facility, not something to offer.
fn kinds() -> Vec<ProviderDef> {
    orrery_harness::features::providers()
        .into_iter()
        .filter(|d| d.id != FIXTURE)
        .collect()
}

/// The row of one of Orrery's own providers that is not installed yet.
fn install_choice(id: &str) -> Choice {
    choice(format!("{INSTALL}{id}"), format!("{id} · not installed"))
}

fn choice(value: impl Into<String>, label: impl Into<String>) -> Choice {
    Choice {
        value: value.into(),
        label: label.into(),
    }
}

/// How often a login the person runs themselves is checked for.
const LOGIN_RECHECK: std::time::Duration = std::time::Duration::from_secs(5);

/// A label's name and its note: `Claude Code (experimental)`.
fn login_words(def: &ProviderDef) -> (String, String) {
    match def.label.split_once(" (") {
        Some((name, tag)) => (name.to_owned(), tag.trim_end_matches(')').to_owned()),
        None => (def.label.clone(), String::new()),
    }
}

/// What `/model` says beside a provider on the person's own login.
pub(super) fn own_login_tail(def: &ProviderDef) -> String {
    match login_words(def) {
        (name, tag) if tag.is_empty() => format!("your {name} login"),
        (name, tag) => format!("your {name} login · {tag}"),
    }
}

/// The logout that goes with a login command.
fn logout_command(login: &str) -> String {
    login
        .strip_suffix("login")
        .map_or_else(|| login.to_owned(), |head| format!("{head}logout"))
}

/// The `oauth` element for a login that is not ready. A refusal naming the
/// command is "not logged in yet"; anything else is what stands in its way, and
/// a "not found" is the program itself missing. `question` is the words under it.
fn login_props(def: &ProviderDef, command: &str, why: &str) -> serde_json::Value {
    let (name, tag) = login_words(def);
    let base = serde_json::json!({
        "title": format!("Sign in through {name}"),
        "short_title": name,
        "step": tag,
        "command": command,
    });
    let mut props = base;
    let o = props.as_object_mut().expect("an object");
    if why.contains(command) {
        o.insert(
            "lead".into(),
            serde_json::json!([format!(
                "Orrery uses your own {name} login. It never sees or stores it."
            )]),
        );
        o.insert(
            "note".into(),
            format!("waiting for {name} · not logged in yet").into(),
        );
        o.insert("short_note".into(), "not logged in yet".into());
        o.insert("keys".into(), "enter check now|esc cancel".into());
        o.insert(
            "question".into(),
            format!("Run `{command}` in any terminal, then come back.").into(),
        );
        return props;
    }
    let missing = why.contains("not found");
    let note = if missing {
        format!("{name} is not on this machine's search path.")
    } else {
        why.to_owned()
    };
    let lead = match (&def.key_help, missing) {
        (Some(page), true) => format!("Install it from {page}, log in, then check again."),
        _ => format!("Fix that, run `{command}`, then check again."),
    };
    o.insert("state".into(), "error".into());
    o.insert("lead".into(), serde_json::json!([lead]));
    o.insert("keys".into(), "enter check now|esc cancel".into());
    o.insert("question".into(), format!("{note} {lead}").into());
    o.insert("note".into(), note.into());
    props
}

/// A method that reads a variable holds a key, which is what `apiKey` holds;
/// one that reads none ends in a stored token.
fn takes_a_key(method: Option<&AuthMethod>) -> bool {
    method.is_none_or(|m| !m.vars.is_empty())
}

impl Flows {
    /// `/providers [name]`.
    pub(super) async fn providers(&self, arg: Option<&str>) -> Result<String, FlowError> {
        let (setups, saved) = self.setups()?;
        // A name that is already here needs no list.
        let known = arg.is_some_and(|name| {
            setups.iter().any(|c| c.name == name)
                || orrery_harness::features::provider(name).is_some()
        });
        let missing = if known {
            Vec::new()
        } else {
            self.uninstalled_providers().await
        };
        if kinds().is_empty() && missing.is_empty() && arg.is_none() {
            return Err(FlowError::Said(
                "no model provider is installed, and the extension list could not be read: `orrery ext browse` says why, or `orrery install <source>`".to_owned(),
            ));
        }
        let picked = match arg {
            Some(name) => self.named(name, &setups, &missing)?,
            None => self.list(&setups, &saved, &missing).await?,
        };
        self.open_choice(&picked, &setups, &saved).await
    }

    /// Orrery's own providers this session does not have: the list's cached
    /// copy, read from the network when there is none, off the flow's thread.
    async fn uninstalled_providers(&self) -> Vec<String> {
        let Some(state) = self.config.user_dir.clone() else {
            return Vec::new();
        };
        let sources = self.extension_sources();
        let own = tokio::task::spawn_blocking(move || p::own_providers(&state, &sources, true))
            .await
            .unwrap_or_default();
        let have: Vec<String> = kinds().into_iter().map(|d| d.id).collect();
        p::uninstalled(&own, &have)
    }

    /// Install one of Orrery's own providers as `/extensions` installs (fetch,
    /// verify, one consent, install), attach it as `/extensions reload` does,
    /// and hand back what it serves.
    async fn install_provider(&self, id: &str) -> Result<ProviderDef, FlowError> {
        use crate::ext_view::act;
        let user_dir = self.config.user_dir.clone().ok_or_else(|| {
            FlowError::Said(format!(
                "no home directory to install into: `orrery install {id} --to workspace`"
            ))
        })?;
        let env = act::Env::of(
            user_dir,
            self.config.workspace.clone(),
            Some(&self.config.resolve()?),
        );
        let what = act::Act {
            what: act::Do::Install,
            ids: vec![id.to_owned()],
        };
        self.publisher.ui_status(
            orrery_proto::AgentState::Loading,
            &format!("installing {id}"),
            None,
        );
        // The batch blocks on the network: its own thread, its consent asked here.
        let (asks_tx, asks_rx) = tokio::sync::oneshot::channel::<Vec<act::Ask>>();
        let (reply_tx, reply_rx) = std::sync::mpsc::channel::<Result<Vec<String>, String>>();
        let (done_tx, done_rx) = tokio::sync::oneshot::channel::<act::Batch>();
        let rows = p::rows_for(&env, id);
        std::thread::spawn(move || {
            let consent = move |asks: &[act::Ask]| {
                let _ = asks_tx.send(asks.to_vec());
                reply_rx
                    .recv()
                    .unwrap_or_else(|_| Err("cancelled".to_owned()))
            };
            let _ = done_tx.send(act::run(&env, &what, &rows, consent, &|_| {}));
        });
        // No consent comes when the fetch or the verify failed: the sender is dropped.
        if let Ok(asks) = asks_rx.await {
            let (prompt, asked) = consent_parts(&act::consent_text(&asks));
            let mut children: Vec<Surface> = asked.iter().map(String::as_str).map(note).collect();
            children.push(Surface::new(SurfaceKind::Question {
                prompt,
                choices: vec![choice("install", "install"), choice("cancel", "cancel")],
                multi: false,
                free: false,
                default: Some("install".to_owned()),
                deadline_ms: None,
            }));
            let answer = match self.ask(titled(&format!("Install {id}"), children)).await {
                Ok(answer) => text_of(&answer)
                    .ok_or_else(|| FlowError::Said("no choice came back".to_owned())),
                Err(e) => Err(e),
            };
            let _ = reply_tx.send(match &answer {
                Ok(picked) if picked == "install" => {
                    Ok(asks.iter().map(|a| a.id.clone()).collect())
                }
                Ok(_) => Ok(Vec::new()),
                Err(e) => Err(e.to_string()),
            });
            if answer? != "install" {
                return Err(FlowError::Cancelled);
            }
        }
        let done = done_rx.await.map_err(|_| {
            FlowError::Said(format!(
                "the install of `{id}` stopped: `orrery install {id}` says why"
            ))
        })?;
        if let Some(item) = done.items.first().filter(|i| i.state != "done") {
            return Err(FlowError::Said(format!(
                "`{id}` was not installed ({}); nothing was set up. `orrery install {id}`, then `/providers {id}`",
                item.fix.as_deref().unwrap_or("no reason given")
            )));
        }
        self.reload_extensions().await?;
        orrery_harness::features::provider(id).ok_or_else(|| {
            FlowError::Said(format!(
                "`{id}` is installed and did not start: `orrery ext ps` says why; then `/extensions reload` and `/providers {id}`"
            ))
        })
    }

    /// Every setup, resolved again: a flow that just wrote one sees it.
    fn setups(&self) -> Result<(Vec<Configured>, Saved), FlowError> {
        let resolved = self.config.resolve()?;
        let profile = resolved.profile.name.clone();
        Ok((
            p::configured(&resolved.values, &profile),
            orrery_harness::saved_models(&resolved.values, &profile),
        ))
    }

    /// What `/providers <name>` opens: a setup's page, a kind's setups, or a
    /// new setup of a kind.
    fn named(
        &self,
        name: &str,
        setups: &[Configured],
        missing: &[String],
    ) -> Result<String, FlowError> {
        if setups.iter().any(|c| c.name == name) {
            return Ok(format!("{OPEN}{name}"));
        }
        if missing.iter().any(|id| id == name) {
            return Ok(format!("{INSTALL}{name}"));
        }
        let Some(def) = orrery_harness::features::provider(name) else {
            let mut known: Vec<String> = setups.iter().map(|c| c.name.clone()).collect();
            known.extend(kinds().into_iter().map(|d| d.id));
            known.extend(missing.iter().cloned());
            known.sort();
            known.dedup();
            return Err(FlowError::Said(format!(
                "`{name}` is neither set up nor a provider this build has. It has: {}",
                known.join(", ")
            )));
        };
        if def.multi && setups.iter().any(|c| c.instance.kind == def.id) {
            return Ok(format!("{KIND}{name}"));
        }
        Ok(format!("{NEW}{name}"))
    }

    /// The name of the setup in use, if any.
    fn in_use(&self) -> Option<String> {
        self.switcher.current().map(|(id, _)| id)
    }

    /// The list: every kind, every setup, then Orrery's own not installed yet.
    async fn list(
        &self,
        setups: &[Configured],
        saved: &BTreeMap<String, Vec<String>>,
        missing: &[String],
    ) -> Result<String, FlowError> {
        let in_use = self.in_use();
        let row = |c: &Configured| {
            let using = if in_use.as_deref() == Some(c.name.as_str()) {
                " · in use"
            } else {
                ""
            };
            let what = if c.def.is_none() {
                format!("`{}` is not in this build", c.instance.kind)
            } else {
                format!("✓ set up · {}", count(models_of(c, saved).len()))
            };
            choice(
                format!("{OPEN}{}", c.name),
                format!("{} {what}{using}", c.name),
            )
        };
        let mut choices: Vec<Choice> = Vec::new();
        let mut shown: Vec<&str> = Vec::new();
        for def in kinds() {
            let of_kind: Vec<&Configured> = setups
                .iter()
                .filter(|c| c.instance.kind == def.id)
                .collect();
            if def.multi {
                let label = match of_kind.len() {
                    0 => format!("{} · not set up", def.id),
                    1 => format!("{} · 1 setup", def.id),
                    n => format!("{} · {n} setups", def.id),
                };
                let value = if of_kind.is_empty() {
                    format!("{NEW}{}", def.id)
                } else {
                    format!("{KIND}{}", def.id)
                };
                choices.push(choice(value, label));
                shown.extend(of_kind.iter().map(|c| c.name.as_str()));
                continue;
            }
            if of_kind.is_empty() {
                choices.push(choice(
                    format!("{NEW}{}", def.id),
                    format!("{} · not set up", def.id),
                ));
            }
            for c in of_kind {
                choices.push(row(c));
                shown.push(&c.name);
            }
        }
        // A setup of a kind this build lacks, or of the fixture: still a
        // table a person wrote, and still one to see or remove.
        for c in setups.iter().filter(|c| !shown.contains(&c.name.as_str())) {
            choices.push(row(c));
        }
        choices.extend(missing.iter().map(|id| install_choice(id)));
        choices.push(choice(DONE, "done"));
        self.choose("Providers", choices, None).await
    }

    /// Act on a picked row.
    async fn open_choice(
        &self,
        picked: &str,
        setups: &[Configured],
        saved: &BTreeMap<String, Vec<String>>,
    ) -> Result<String, FlowError> {
        if picked == DONE {
            return Ok(String::new());
        }
        if let Some(name) = picked.strip_prefix(OPEN) {
            let c = setups
                .iter()
                .find(|c| c.name == name)
                .ok_or_else(|| FlowError::Said(format!("`{name}` is not set up")))?;
            return self.page(c, saved).await;
        }
        if let Some(id) = picked.strip_prefix(INSTALL) {
            let def = self.install_provider(id).await?;
            return self.setup(&def, setups).await;
        }
        let kind = picked
            .strip_prefix(NEW)
            .or_else(|| picked.strip_prefix(KIND))
            .ok_or_else(|| FlowError::Said(format!("`{picked}` is not a provider")))?;
        let def = orrery_harness::features::provider(kind).ok_or_else(|| {
            FlowError::Said(format!(
                "this build has no `{kind}` provider. It has: {}",
                orrery_harness::features::provider_ids()
            ))
        })?;
        if picked.starts_with(KIND) {
            let mut choices: Vec<Choice> = setups
                .iter()
                .filter(|c| c.instance.kind == def.id)
                .map(|c| {
                    let endpoint = c.raw.base_url().unwrap_or("its default endpoint");
                    choice(
                        format!("{OPEN}{}", c.name),
                        format!(
                            "{} ✓ set up · {} · {endpoint}",
                            c.name,
                            count(models_of(c, saved).len())
                        ),
                    )
                })
                .collect();
            choices.push(choice(format!("{NEW}{}", def.id), "+ new setup…"));
            let again = self
                .choose(&format!("{} setups", def.id), choices, None)
                .await?;
            return Box::pin(self.open_choice(&again, setups, saved)).await;
        }
        self.setup(&def, setups).await
    }

    /// Set a provider up: the steps its declaration asks for, checked, then
    /// saved as one table and put in use.
    async fn setup(&self, def: &ProviderDef, setups: &[Configured]) -> Result<String, FlowError> {
        if let Some(command) = &def.login_command {
            return self.setup_by_login(def, command).await;
        }
        let short = short_label(def);
        let methods: Vec<AuthMethod> = match &def.auth {
            Some(_) => orrery_harness::features::named_auth(
                &def.id,
                &ProviderSettings::new(),
                self.switcher.state_dir(),
            )
            .map(|auth| auth.methods().to_vec())
            .unwrap_or_default(),
            None => Vec::new(),
        };
        let ask_name = def.multi;
        let ask_endpoint = def.endpoint == Endpoint::Required;
        let ask_method = methods.len() > 1;
        let ask_key = def.auth.is_some();
        let mut steps = Steps {
            label: short.clone(),
            total: [ask_name, ask_endpoint, ask_method, ask_key, true]
                .iter()
                .filter(|asked| **asked)
                .count(),
            at: 0,
        };

        let name = if ask_name {
            self.ask_name(def, setups, &steps.next()).await?
        } else {
            def.id.clone()
        };
        let mut written = Written {
            name: name.clone(),
            kind: def.id.clone(),
            ..Written::default()
        };
        if ask_endpoint {
            let title = steps.next();
            written.base_url = self.ask_endpoint(&title, &short, None, true).await?;
        }
        let method = if ask_method {
            let title = steps.next();
            let picked = self
                .choose_titled(
                    &title,
                    &format!("How do you sign in to {short}?"),
                    methods.iter().map(|m| choice(m.id, m.label)).collect(),
                    methods.first().map(|m| m.id.to_owned()),
                )
                .await?;
            methods.iter().find(|m| m.id == picked).copied()
        } else {
            methods.first().copied()
        };

        let mut checked = None;
        if ask_key {
            let title = steps.next();
            if takes_a_key(method.as_ref()) {
                let optional = self
                    .key_is_optional(&written.name, &written.settings(&ProviderSettings::new()))
                    .await;
                let (key, row) = self
                    .ask_key(def, &written, &ProviderSettings::new(), &title, optional)
                    .await?;
                written.api_key = key;
                checked = Some(row);
            } else if let Some(method) = method {
                self.sign_in(&written, &title, method).await?;
                written.auth = Some(method.id.to_owned());
            }
        }

        let title = steps.next();
        let row = match checked {
            Some(row) => row,
            None => {
                self.check(&written, &ProviderSettings::new(), &short)
                    .await?
            }
        };
        let model = self.pick_model(&title, &short, &row).await?;
        written.model = Some(model.clone());

        let mut user = self.config.user_config()?;
        written.write(&mut user);
        user.save()?;
        // Read back from the file, as the next start will: what the session
        // switches to is what the configuration says, not what the flow held.
        let settings = self.settings_of(&name)?;
        self.use_model(&name, &model, settings)?;
        Ok(format!(
            "**{name}** is set up as `[providers.{name}]`; `/providers {name}` changes it.\n"
        ))
    }

    /// A provider whose login the person runs themselves: not ready shows the
    /// command and watches for it; ready asks once and writes the table.
    async fn setup_by_login(&self, def: &ProviderDef, command: &str) -> Result<String, FlowError> {
        let written = Written {
            name: def.id.clone(),
            kind: def.id.clone(),
            ..Written::default()
        };
        let row = self.wait_for_login(def, command, &written).await?;
        self.consent_to_login(def, command).await?;
        let (name, _) = login_words(def);
        let model = self
            .pick_model(&format!("Set up {name}"), &name, &row)
            .await?;
        let mut written = written;
        written.model = Some(model.clone());
        let mut user = self.config.user_config()?;
        written.write(&mut user);
        user.save()?;
        let settings = self.settings_of(&written.name)?;
        self.use_model(&written.name, &model, settings)?;
        Ok(format!(
            "**{0}** is set up as `[providers.{0}]`; `/providers {0}` changes it.\n",
            written.name
        ))
    }

    /// Ask the provider until it answers. Rechecked every [`LOGIN_RECHECK`], and
    /// on "check now"; Esc stops it. A script gets the same question, with the
    /// command in its words.
    async fn wait_for_login(
        &self,
        def: &ProviderDef,
        command: &str,
        written: &Written,
    ) -> Result<Listing, FlowError> {
        const NODE: &str = "login";
        let base = ProviderSettings::new();
        loop {
            let row = self.listing(written, &base).await;
            if self.cancel_token().is_cancelled() {
                return Err(FlowError::Cancelled);
            }
            let why = match &row.listed {
                Listed::Models(_) | Listed::CannotList => return Ok(row),
                Listed::Failed(why) | Listed::Refused(why) => why.clone(),
            };
            // A policy refusal does not change by logging in, so waiting on it never ends.
            // shortcut: told apart by the fix every policy refusal names; a typed `Listed` variant is the upgrade.
            if why.contains("[permissions") {
                return Err(FlowError::Said(format!(
                    "{} cannot be set up: {why}",
                    login_words(def).0
                )));
            }
            let props = login_props(def, command, &why);
            let prompt = props["question"].as_str().unwrap_or_default().to_owned();
            self.publisher.ui_notice(
                NODE,
                orrery_proto::Node::new(orrery_proto::NodeKind::Element {
                    el: "oauth".to_owned(),
                    props,
                }),
            );
            let close = tokio_util::sync::CancellationToken::new();
            let stop = tokio_util::sync::CancellationToken::new();
            let question = Surface::new(SurfaceKind::Question {
                prompt,
                choices: vec![choice("check", "check now")],
                multi: false,
                free: false,
                default: Some("check".to_owned()),
                deadline_ms: None,
            });
            let (answer, changed) = tokio::join!(
                async {
                    let answer = self.ask_closing(question, &close).await;
                    stop.cancel();
                    answer
                },
                async {
                    loop {
                        tokio::select! {
                            () = stop.cancelled() => return false,
                            () = tokio::time::sleep(LOGIN_RECHECK) => {}
                        }
                        let again = tokio::select! {
                            () = stop.cancelled() => return false,
                            again = self.listing(written, &base) => again,
                        };
                        let same = matches!(
                            &again.listed,
                            Listed::Failed(w) | Listed::Refused(w) if *w == why
                        );
                        if !same {
                            close.cancel();
                            return true;
                        }
                    }
                }
            );
            self.publisher.ui_drop(NODE);
            if !changed {
                answer?;
            }
        }
    }

    /// The screen before using it: what runs what, and what it can cost.
    async fn consent_to_login(&self, def: &ProviderDef, command: &str) -> Result<(), FlowError> {
        const NODE: &str = "login-consent";
        let (name, tag) = login_words(def);
        self.publisher.ui_notice(
            NODE,
            orrery_proto::Node::new(orrery_proto::NodeKind::Element {
                el: "oauth".to_owned(),
                props: serde_json::json!({
                    "title": format!("Use {name} with Orrery"),
                    "short_title": name,
                    "step": tag,
                    "command": command,
                    "state": "approved",
                    "note": format!("Logged in to {name}"),
                    "lead": [
                        "Orrery runs the agent, its tools and your approvals.",
                        format!("{name} only makes the model calls, on your plan's limits."),
                    ],
                    "warn": def.login_warning,
                    "foot": def.login_foot,
                    "keys": "enter continue|esc cancel",
                }),
            }),
        );
        let picked = self
            .choose(
                &format!("Use {name} with Orrery?"),
                vec![choice("continue", "continue"), choice("cancel", "cancel")],
                Some("continue".to_owned()),
            )
            .await;
        self.publisher.ui_drop(NODE);
        if picked? == "continue" {
            Ok(())
        } else {
            Err(FlowError::Cancelled)
        }
    }

    /// The resolved table of one setup.
    fn settings_of(&self, name: &str) -> Result<ProviderSettings, FlowError> {
        let (setups, _) = self.setups()?;
        setups
            .into_iter()
            .find(|c| c.name == name)
            .map(|c| c.raw)
            .ok_or_else(|| FlowError::Said(format!("`{name}` was saved and is not in the configuration: a workspace layer may override it")))
    }

    /// A name for a second (or first) setup of a kind that may have several.
    async fn ask_name(
        &self,
        def: &ProviderDef,
        setups: &[Configured],
        title: &str,
    ) -> Result<String, FlowError> {
        let taken = |n: &str| setups.iter().any(|c| c.name == n);
        let suggest = if taken(&def.id) {
            (2..)
                .map(|n| format!("{}-{n}", def.id))
                .find(|n| !taken(n))
                .unwrap_or_else(|| def.id.clone())
        } else {
            def.id.clone()
        };
        loop {
            let answer = self
                .ask(titled(
                    title,
                    vec![Surface::new(SurfaceKind::Form {
                        fields: vec![Field {
                            name: "name".to_owned(),
                            label: format!("Name for this setup (Enter keeps {suggest})"),
                            kind: FieldKind::Text {},
                            required: false,
                            default: Some(suggest.clone()),
                        }],
                        submit: "Next".to_owned(),
                    })],
                ))
                .await?;
            let typed = field(&answer, "name");
            let name = if typed.is_empty() {
                suggest.clone()
            } else {
                typed
            };
            if !is_name(&name) {
                self.say(
                    &format!("`{name}` is not a name: letters, digits, `-` and `_`"),
                    TextStyle::Warning,
                );
                continue;
            }
            if taken(&name) {
                self.say(
                    &format!("`{name}` is already set up: `/providers {name}` changes it. Pick another name."),
                    TextStyle::Warning,
                );
                continue;
            }
            return Ok(name);
        }
    }

    /// An endpoint. `required`: no empty answer. Otherwise empty means "its
    /// own default", said as `None`.
    async fn ask_endpoint(
        &self,
        title: &str,
        short: &str,
        current: Option<&str>,
        required: bool,
    ) -> Result<Option<String>, FlowError> {
        let label = if required {
            "Endpoint URL (e.g. http://localhost:8080/v1)".to_owned()
        } else {
            format!("{short} endpoint URL (Enter keeps its own)")
        };
        loop {
            let answer = self
                .ask(titled(
                    title,
                    vec![Surface::new(SurfaceKind::Form {
                        fields: vec![Field {
                            name: "baseUrl".to_owned(),
                            label: label.clone(),
                            kind: FieldKind::Text {},
                            required,
                            default: current.map(str::to_owned),
                        }],
                        submit: "Next".to_owned(),
                    })],
                ))
                .await?;
            let typed = field(&answer, "baseUrl");
            if typed.is_empty() && !required {
                return Ok(None);
            }
            if is_url(&typed) {
                // Typing it is the answer a session would ask for (decision 0112).
                super::approve_typed_endpoint(&typed);
                return Ok(Some(typed));
            }
            self.say(
                &format!("`{typed}` is not an endpoint: it starts with http:// or https://, e.g. http://localhost:8080/v1"),
                TextStyle::Warning,
            );
        }
    }

    /// The key, typed or `$VAR`, checked by listing the provider's models
    /// before anything is saved. A refused key is asked for again.
    ///
    /// `optional`: the provider works without one (a local server behind a
    /// generic endpoint), so an empty answer is "none", said as `None`.
    async fn ask_key(
        &self,
        def: &ProviderDef,
        written: &Written,
        base: &ProviderSettings,
        title: &str,
        optional: bool,
    ) -> Result<(Option<String>, Listing), FlowError> {
        let short = short_label(def);
        // A variable the provider reads that is already set here: offered as
        // the answer, so the file names it rather than holding the key.
        let from_env = def
            .vars
            .iter()
            .find(|v| std::env::var(v.name).is_ok_and(|value| !value.trim().is_empty()))
            .map(|v| format!("${}", v.name));
        loop {
            let mut children = Vec::new();
            if let Some(help) = &def.key_help {
                children.push(note(&format!("Get a key: {help}")));
            }
            children.push(note(
                "Paste the key, or type $NAME to read it from that environment variable, so the file never holds it.",
            ));
            if let Some(var) = &from_env {
                children.push(note(&format!("Enter uses {var}, which is set here.")));
            } else if optional {
                children.push(note("Enter with nothing: this endpoint takes no key."));
            }
            children.push(Surface::new(SurfaceKind::Form {
                fields: vec![Field {
                    name: "apiKey".to_owned(),
                    label: p::key_label(def),
                    kind: FieldKind::Secret {},
                    required: from_env.is_none() && !optional,
                    default: from_env.clone(),
                }],
                submit: "Check".to_owned(),
            }));
            let answer = self.ask(titled(title, children)).await?;
            let typed = match field(&answer, "apiKey") {
                typed if typed.is_empty() => from_env.clone().unwrap_or_default(),
                typed => typed,
            };
            if typed.is_empty() && !optional {
                self.say(&format!("{short} needs a key here."), TextStyle::Warning);
                continue;
            }
            if let Some(KeyRef::Var(var)) = KeyRef::parse(&typed)
                && KeyRef::Var(var.clone()).resolve().is_none()
            {
                self.say(
                    &format!("`${var}` is not set in this environment: set it and start orrery again, or paste the key itself."),
                    TextStyle::Warning,
                );
                continue;
            }
            let key = (!typed.is_empty()).then_some(typed);
            let mut trial = written.clone();
            trial.api_key.clone_from(&key);
            // No key means none at all, not the one the table held before.
            let base: ProviderSettings = base.iter().filter(|(k, _)| *k != "api_key").collect();
            self.publisher.ui_status(
                orrery_proto::AgentState::Loading,
                "checking the key",
                Some("esc to cancel"),
            );
            let row = self.listing(&trial, &base).await;
            match &row.listed {
                Listed::Refused(why) => self.say(
                    &format!("{short} refused that key ({why}). Try another, or Esc to stop; nothing was saved."),
                    TextStyle::Warning,
                ),
                Listed::Failed(why) => self.say(
                    &format!("{short} did not answer ({why}). Check the key, or Esc to stop; nothing was saved."),
                    TextStyle::Warning,
                ),
                Listed::Models(_) | Listed::CannotList => return Ok((key, row)),
            }
        }
    }

    /// Whether this provider works with no key at all: its sign-in says
    /// "anonymous" when it has none.
    async fn key_is_optional(&self, name: &str, settings: &ProviderSettings) -> bool {
        let bare: ProviderSettings = settings.iter().filter(|(k, _)| *k != "api_key").collect();
        match orrery_harness::features::named_auth(name, &bare, self.switcher.state_dir()) {
            Ok(auth) => matches!(auth.state().await, Ok(AuthState::Anonymous)),
            Err(_) => false,
        }
    }

    /// Ask the provider for its models with exactly what would be saved.
    async fn listing(&self, written: &Written, base: &ProviderSettings) -> Listing {
        let cancel = self.cancel_token();
        let settings = written.settings(base);
        tokio::select! {
            row = models::list_one(
                &written.name,
                &settings,
                &[],
                self.switcher.state_dir(),
                models::DEFAULT_TIMEOUT,
            ) => row,
            () = cancel.cancelled() => Listing {
                id: written.name.clone(),
                label: written.name.clone(),
                configured: None,
                saved: Vec::new(),
                listed: Listed::Failed("cancelled".to_owned()),
            },
        }
    }

    /// The check a provider with no key step gets: it must answer, or
    /// nothing is saved.
    async fn check(
        &self,
        written: &Written,
        base: &ProviderSettings,
        short: &str,
    ) -> Result<Listing, FlowError> {
        if self.cancel_token().is_cancelled() {
            return Err(FlowError::Cancelled);
        }
        let row = self.listing(written, base).await;
        let at = written
            .base_url
            .as_deref()
            .map_or_else(|| "its default endpoint".to_owned(), |u| format!("`{u}`"));
        match &row.listed {
            Listed::Refused(why) => Err(FlowError::Said(format!(
                "{short} refused the credential ({why}); nothing was saved. `/providers {}` to try again",
                written.kind
            ))),
            Listed::Failed(why) => Err(FlowError::Said(format!(
                "{short} did not answer at {at} ({why}); nothing was saved. Start it, or `/providers {}` with the endpoint it listens on",
                written.kind
            ))),
            _ => Ok(row),
        }
    }

    /// A sign-in that ends in a stored token: the provider's own flow,
    /// answered here, with the method already picked.
    async fn sign_in(
        &self,
        written: &Written,
        title: &str,
        method: AuthMethod,
    ) -> Result<(), FlowError> {
        let auth = orrery_harness::features::named_auth(
            &written.name,
            &written.settings(&ProviderSettings::new()),
            self.switcher.state_dir(),
        )
        .map_err(|e| FlowError::Said(e.to_string()))?;
        let ctx = HubCtx {
            flows: self,
            title: Some(title.to_owned()),
            preset: Some(method.id.to_owned()),
        };
        match auth.login(&ctx).await {
            Ok(AuthState::Ready { .. } | AuthState::Anonymous) => Ok(()),
            Ok(other) => Err(FlowError::Said(format!(
                "{} is not signed in: {}",
                written.name,
                serde_json::to_string(&other).unwrap_or_default()
            ))),
            Err(ProviderError::Auth(why)) if why.contains("cancel") => Err(FlowError::Cancelled),
            Err(e) => Err(e.into()),
        }
    }

    /// One of the models a provider listed, or one typed by id.
    async fn pick_model(
        &self,
        title: &str,
        short: &str,
        row: &Listing,
    ) -> Result<String, FlowError> {
        let offered = row.offered();
        if offered.is_empty() {
            return self
                .type_titled(title, &format!("Model id, as {short} names it"))
                .await;
        }
        let mut choices: Vec<Choice> = offered
            .iter()
            .map(|m| {
                choice(
                    m.id.clone(),
                    m.label
                        .as_ref()
                        .map_or_else(|| m.id.clone(), |l| format!("{}  ({l})", m.id)),
                )
            })
            .collect();
        choices.push(choice(TYPE_MODEL, "type a model id…"));
        let picked = self
            .choose_titled(
                title,
                "Which model to use?",
                choices,
                row.configured.clone(),
            )
            .await?;
        if picked == TYPE_MODEL {
            self.type_titled(title, &format!("Model id, as {short} names it"))
                .await
        } else {
            Ok(picked)
        }
    }

    /// A question, under a title.
    async fn choose_titled(
        &self,
        title: &str,
        prompt: &str,
        choices: Vec<Choice>,
        default: Option<String>,
    ) -> Result<String, FlowError> {
        let answer = self
            .ask(titled(
                title,
                vec![Surface::new(SurfaceKind::Question {
                    prompt: prompt.to_owned(),
                    choices,
                    multi: false,
                    free: false,
                    default,
                    deadline_ms: None,
                })],
            ))
            .await?;
        text_of(&answer).ok_or_else(|| FlowError::Said("no choice came back".to_owned()))
    }

    /// A line of free text, under a title.
    async fn type_titled(&self, title: &str, prompt: &str) -> Result<String, FlowError> {
        let answer = self
            .ask(titled(
                title,
                vec![Surface::new(SurfaceKind::Question {
                    prompt: prompt.to_owned(),
                    choices: Vec::new(),
                    multi: false,
                    free: true,
                    default: None,
                    deadline_ms: None,
                })],
            ))
            .await?;
        let text = text_of(&answer).unwrap_or_default().trim().to_owned();
        if text.is_empty() || text.contains(char::is_whitespace) {
            return Err(FlowError::Said(format!(
                "`{text}` is not a model id: one word, as the provider names it"
            )));
        }
        Ok(text)
    }

    /// A setup's page: what it is, and what can be done to it.
    async fn page(
        &self,
        c: &Configured,
        saved: &BTreeMap<String, Vec<String>>,
    ) -> Result<String, FlowError> {
        let in_use = self.in_use().as_deref() == Some(c.name.as_str());
        let Some(def) = c.def.clone() else {
            self.say(
                &format!(
                    "{} names the provider `{}`, which this build does not have.",
                    c.name, c.instance.kind
                ),
                TextStyle::Warning,
            );
            let picked = self
                .choose(
                    &c.name,
                    vec![choice("remove", "remove it"), choice("done", "done")],
                    Some("done".to_owned()),
                )
                .await?;
            return if picked == "remove" {
                self.remove(c, in_use).await
            } else {
                Ok(String::new())
            };
        };
        let short = short_label(&def);
        let key = p::key_from(c, self.switcher.state_dir()).await;
        let models = models_of(c, saved);

        let mut lines = vec![format!("{} · {}", c.name, def.label)];
        if !c.instance.is_default() {
            lines.push(format!("  kind      {}", c.instance.kind));
        }
        let endpoint = match (c.raw.base_url(), &def.endpoint) {
            (Some(url), _) => url.to_owned(),
            (None, Endpoint::Fixed(url) | Endpoint::Default(url)) => format!("{url} (its own)"),
            (None, _) => "not set".to_owned(),
        };
        lines.push(format!("  endpoint  {endpoint}"));
        if def.auth.is_some() || c.instance.key.is_some() {
            lines.push(format!("  key       {}", key.words()));
        }
        lines.push(format!(
            "  model     {}",
            c.raw.model().unwrap_or("none yet")
        ));
        if models.len() > 1 {
            lines.push(format!("  models    {}", models.join(", ")));
        }
        for spec in &def.settings {
            if let Some(value) = c.raw.get(&p::snake(&spec.key)) {
                lines.push(format!("  {}  {value}", spec.key));
            }
        }
        if in_use {
            lines.push("  in use".to_owned());
        }
        self.say(&lines.join("\n"), TextStyle::Plain);

        let mut choices = Vec::new();
        if !in_use {
            choices.push(choice("use", "use it"));
        }
        if def.auth.is_some() {
            choices.push(choice("key", "change key"));
        }
        if def.login_command.is_some() {
            choices.push(choice("login", "sign in again"));
            choices.push(choice("logout", "sign out"));
        }
        if !matches!(def.endpoint, Endpoint::Fixed(_)) {
            choices.push(choice("endpoint", "change endpoint"));
        }
        choices.push(choice("models", "models: add one"));
        if !def.settings.is_empty() {
            choices.push(choice("advanced", "advanced settings"));
        }
        if def.auth.is_some() {
            // "Sign in again" is for a sign-in that is not a key (OAuth):
            // a key is changed with "change key".
            let signs_in =
                orrery_harness::features::named_auth(&c.name, &c.raw, self.switcher.state_dir())
                    .is_ok_and(|auth| auth.methods().iter().any(|m| !takes_a_key(Some(m))));
            if signs_in {
                choices.push(choice("signin", "sign in again"));
            }
            choices.push(choice("signout", "sign out"));
        }
        choices.push(choice("remove", "remove"));
        choices.push(choice("done", "done"));
        let picked = self
            .choose(
                &format!("{} · {short}", c.name),
                choices,
                Some("done".to_owned()),
            )
            .await?;
        let title = format!("{} · {short}", c.name);
        match picked.as_str() {
            "use" => self.use_setup(c, saved).await,
            "key" => self.change_key(c, &def, &title).await,
            "endpoint" => self.change_endpoint(c, &def, &title).await,
            "models" => self.add_models(c, &def, saved, &title).await,
            "advanced" => self.advanced(c, &def, &title).await,
            "signin" => self.sign_in_again(c, &def, &title).await,
            "signout" => self.sign_out(c, &key).await,
            "login" => {
                let command = def.login_command.clone().unwrap_or_default();
                self.wait_for_login(&def, &command, &Self::written_for(c))
                    .await?;
                Ok(format!("**{}** is logged in.\n", c.name))
            }
            "logout" => Ok(format!(
                "Orrery holds no login here: run `{}`.\n",
                logout_command(def.login_command.as_deref().unwrap_or_default())
            )),
            "remove" => self.remove(c, in_use).await,
            _ => Ok(String::new()),
        }
    }

    /// Point the session at a setup, with its model — or pick one.
    async fn use_setup(
        &self,
        c: &Configured,
        saved: &BTreeMap<String, Vec<String>>,
    ) -> Result<String, FlowError> {
        let model = match c.raw.model() {
            Some(model) => model.to_owned(),
            None => {
                let short = c.def.as_ref().map_or_else(|| c.name.clone(), short_label);
                let added = saved.get(&c.name).cloned().unwrap_or_default();
                let row = models::list_one(
                    &c.name,
                    &c.raw,
                    &added,
                    self.switcher.state_dir(),
                    models::DEFAULT_TIMEOUT,
                )
                .await;
                self.pick_model(&format!("Use {}", c.name), &short, &row)
                    .await?
            }
        };
        self.use_model(&c.name, &model, c.raw.clone())
    }

    /// Save one table's changes, and — when it is the setup in use — rebuild
    /// the session's provider from the file, so a new key or endpoint takes
    /// from the next message.
    fn save_and_refresh(&self, written: &Written) -> Result<String, FlowError> {
        let mut user = self.config.user_config()?;
        written.write(&mut user);
        user.save()?;
        if let Some((id, model)) = self.switcher.current()
            && id == written.name
        {
            let settings = self.settings_of(&written.name)?;
            self.switcher
                .switch(
                    &ProviderChoice::Named {
                        id: id.clone(),
                        settings,
                    },
                    &model,
                )
                .map_err(|e| FlowError::Said(e.to_string()))?;
        }
        Ok(user.path().display().to_string())
    }

    /// The table's own identity, and nothing else yet.
    fn written_for(c: &Configured) -> Written {
        Written {
            name: c.name.clone(),
            kind: c.instance.kind.clone(),
            ..Written::default()
        }
    }

    async fn change_key(
        &self,
        c: &Configured,
        def: &ProviderDef,
        title: &str,
    ) -> Result<String, FlowError> {
        let mut written = Self::written_for(c);
        let (key, _) = self
            .ask_key(
                def,
                &written,
                &c.raw,
                &format!("{title} · key"),
                self.key_is_optional(&c.name, &c.raw).await,
            )
            .await?;
        // None removes the key: the endpoint takes none.
        let removed = key.is_none();
        written.api_key = Some(key.unwrap_or_default());
        let saved = self.save_and_refresh(&written)?;
        Ok(if removed {
            format!(
                "**{}** has no key now: `apiKey` is gone from `{saved}`.\n",
                c.name
            )
        } else {
            format!(
                "The key for **{}** is saved as `apiKey` in `{saved}`.\n",
                c.name
            )
        })
    }

    async fn change_endpoint(
        &self,
        c: &Configured,
        def: &ProviderDef,
        title: &str,
    ) -> Result<String, FlowError> {
        let short = short_label(def);
        let required = def.endpoint == Endpoint::Required;
        let url = self
            .ask_endpoint(
                &format!("{title} · endpoint"),
                &short,
                c.raw.base_url(),
                required,
            )
            .await?;
        let mut written = Self::written_for(c);
        written.base_url = Some(url.clone().unwrap_or_default());
        // Checked before it is saved: an endpoint nothing answers at is a
        // setup that fails on the next message.
        let trial: ProviderSettings = c.raw.iter().filter(|(k, _)| *k != "base_url").collect();
        let probe = Written {
            base_url: url.clone(),
            ..Self::written_for(c)
        };
        self.check(&probe, &trial, &short).await?;
        let saved = self.save_and_refresh(&written)?;
        Ok(match url {
            Some(url) => format!("**{}** now dials `{url}`. Saved to `{saved}`.\n", c.name),
            None => format!(
                "**{}** dials its own default endpoint again. Saved to `{saved}`.\n",
                c.name
            ),
        })
    }

    async fn add_models(
        &self,
        c: &Configured,
        def: &ProviderDef,
        saved: &BTreeMap<String, Vec<String>>,
        title: &str,
    ) -> Result<String, FlowError> {
        let short = short_label(def);
        let have = models_of(c, saved);
        let row = models::list_one(
            &c.name,
            &c.raw,
            &[],
            self.switcher.state_dir(),
            models::DEFAULT_TIMEOUT,
        )
        .await;
        if let Listed::Failed(why) | Listed::Refused(why) = &row.listed {
            self.say(
                &format!("{short} could not list its models: {why}"),
                TextStyle::Warning,
            );
        }
        let mut choices: Vec<Choice> = row
            .offered()
            .into_iter()
            .filter(|m| !have.contains(&m.id))
            .map(|m| choice(m.id.clone(), m.id))
            .collect();
        choices.push(choice(TYPE_MODEL, "type a model id…"));
        let picked = self
            .choose_titled(
                &format!("{title} · models"),
                &format!("Add which {short} model? ({} already)", have.len()),
                choices,
                None,
            )
            .await?;
        let model = if picked == TYPE_MODEL {
            self.type_titled(
                &format!("{title} · models"),
                &format!("Model id, as {short} names it"),
            )
            .await?
        } else {
            picked
        };
        let mut user = self.config.user_config()?;
        let added = user.add_model(&c.name, &model);
        user.save()?;
        Ok(if added {
            format!(
                "Added `{model}` to **{}** (`models` in `{}`). `/model` offers it.\n",
                c.name,
                user.path().display()
            )
        } else {
            format!("**{}** already has `{model}`.\n", c.name)
        })
    }

    async fn advanced(
        &self,
        c: &Configured,
        def: &ProviderDef,
        title: &str,
    ) -> Result<String, FlowError> {
        let title = format!("{title} · advanced");
        let choices = def
            .settings
            .iter()
            .map(|s| {
                let now = c
                    .raw
                    .get(&p::snake(&s.key))
                    .map_or_else(|| "its default".to_owned(), str::to_owned);
                choice(s.key.clone(), format!("{} = {now} — {}", s.key, s.help))
            })
            .collect();
        let key = self
            .choose_titled(&title, "Which setting?", choices, None)
            .await?;
        let spec = def
            .settings
            .iter()
            .find(|s| s.key == key)
            .ok_or_else(|| FlowError::Said(format!("`{key}` is not a {} setting", def.id)))?;
        let current = c.raw.get(&p::snake(&spec.key)).map(str::to_owned);
        let value = if spec.choices.is_empty() {
            let answer = self
                .ask(titled(
                    &title,
                    vec![Surface::new(SurfaceKind::Form {
                        fields: vec![Field {
                            name: "value".to_owned(),
                            label: format!(
                                "{} (Enter with nothing puts its default back)",
                                spec.label
                            ),
                            kind: FieldKind::Text {},
                            required: false,
                            default: current,
                        }],
                        submit: "Save".to_owned(),
                    })],
                ))
                .await?;
            field(&answer, "value")
        } else {
            let mut choices: Vec<Choice> = spec
                .choices
                .iter()
                .map(|v| choice(v.clone(), v.clone()))
                .collect();
            choices.push(choice("", "its default"));
            self.choose_titled(&title, &spec.label, choices, current)
                .await?
        };
        let mut written = Self::written_for(c);
        written.extra.push((spec.key.clone(), value.clone()));
        let saved = self.save_and_refresh(&written)?;
        Ok(if value.is_empty() {
            format!(
                "`{}` is back to its default for **{}**. Saved to `{saved}`.\n",
                spec.key, c.name
            )
        } else {
            format!(
                "`{} = \"{value}\"` for **{}**. Saved to `{saved}`.\n",
                spec.key, c.name
            )
        })
    }

    async fn sign_in_again(
        &self,
        c: &Configured,
        def: &ProviderDef,
        title: &str,
    ) -> Result<String, FlowError> {
        let methods: Vec<AuthMethod> =
            orrery_harness::features::named_auth(&c.name, &c.raw, self.switcher.state_dir())
                .map(|auth| auth.methods().to_vec())
                .unwrap_or_default();
        let title = format!("{title} · sign in");
        let method = if methods.len() > 1 {
            let picked = self
                .choose_titled(
                    &title,
                    &format!("How do you sign in to {}?", short_label(def)),
                    methods.iter().map(|m| choice(m.id, m.label)).collect(),
                    methods.first().map(|m| m.id.to_owned()),
                )
                .await?;
            methods.iter().find(|m| m.id == picked).copied()
        } else {
            methods.first().copied()
        };
        if takes_a_key(method.as_ref()) {
            return self.change_key(c, def, &title).await;
        }
        let Some(method) = method else {
            return Ok(String::new());
        };
        let mut written = Self::written_for(c);
        self.sign_in(&written, &title, method).await?;
        written.auth = Some(method.id.to_owned());
        self.save_and_refresh(&written)?;
        Ok(format!("Signed in to **{}**.\n", c.name))
    }

    /// Forget the stored sign-in, and a key this file holds for it.
    async fn sign_out(&self, c: &Configured, key: &KeyFrom) -> Result<String, FlowError> {
        if let Ok(auth) =
            orrery_harness::features::named_auth(&c.name, &c.raw, self.switcher.state_dir())
        {
            auth.logout().await?;
        }
        let mut user = self.config.user_config()?;
        let held_here = user.setting(&c.name, "apiKey").is_some();
        if held_here {
            user.upsert_provider(&c.name, &[("apiKey", "")]);
            user.save()?;
        }
        let mut out = format!("Signed out of **{}**", c.name);
        if held_here {
            out.push_str(&format!(
                "; its `apiKey` is gone from `{}`",
                user.path().display()
            ));
        }
        out.push('.');
        // A key that still arrives from elsewhere is said, not hidden.
        let after = self.setups()?.0.into_iter().find(|s| s.name == c.name);
        if let Some(after) = after {
            match p::key_from(&after, self.switcher.state_dir()).await {
                KeyFrom::Env(var) => out.push_str(&format!(
                    " `{var}` is still set in the environment, and is still used."
                )),
                KeyFrom::Config | KeyFrom::Var { .. } => {
                    out.push_str(" A workspace layer still sets its `apiKey`.")
                }
                _ => {}
            }
        } else if matches!(key, KeyFrom::Env(_)) {
            out.push_str(" A key in the environment is still used.");
        }
        out.push('\n');
        Ok(out)
    }

    async fn remove(&self, c: &Configured, in_use: bool) -> Result<String, FlowError> {
        let mut user = self.config.user_config()?;
        if !user.providers().contains(&c.name) {
            return Err(FlowError::Said(format!(
                "`{}` is set up by a workspace layer, not in `{}`: it is removed from that workspace's config",
                c.name,
                user.path().display()
            )));
        }
        let sure = self
            .choose(
                &format!("Remove {}, and any sign-in stored for it?", c.name),
                vec![choice("remove", "remove it"), choice("keep", "keep it")],
                Some("keep".to_owned()),
            )
            .await?;
        if sure != "remove" {
            return Ok(String::new());
        }
        if c.def.as_ref().is_some_and(|d| d.auth.is_some())
            && let Ok(auth) =
                orrery_harness::features::named_auth(&c.name, &c.raw, self.switcher.state_dir())
        {
            let _ = auth.logout().await;
        }
        user.remove_provider(&c.name);
        user.save()?;
        let mut out = format!("Removed **{}** from `{}`.", c.name, user.path().display());
        if in_use {
            out.push_str(" This session keeps using it until `/model` picks another.");
        }
        out.push('\n');
        Ok(out)
    }
}

/// The consent as its question and one line per extension: a line break inside
/// a question's prompt reaches the client as a control character.
fn consent_parts(text: &str) -> (String, Vec<String>) {
    let mut lines = text.lines().map(str::trim).filter(|l| !l.is_empty());
    let prompt = lines.next().unwrap_or("Install?").to_owned();
    (prompt, lines.map(str::to_owned).collect())
}

/// A muted line inside a step.
fn note(text: &str) -> Surface {
    Surface::new(SurfaceKind::Text {
        value: text.to_owned(),
        style: Some(TextStyle::Muted),
    })
}

/// One form field's answer, trimmed.
fn field(answer: &serde_json::Value, name: &str) -> String {
    answer
        .get(name)
        .and_then(serde_json::Value::as_str)
        .unwrap_or_default()
        .trim()
        .to_owned()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_install_consent_has_no_line_break_inside_a_line() {
        let (prompt, asked) =
            consent_parts("Install 1 extension? It asks for:\n  anthropic 0.3.0: network");
        assert_eq!(prompt, "Install 1 extension? It asks for:");
        assert_eq!(asked, vec!["anthropic 0.3.0: network"]);
        assert!(!prompt.contains('\n') && asked.iter().all(|l| !l.contains('\n')));
    }

    #[test]
    fn a_step_says_where_it_stands() {
        let mut steps = Steps {
            label: "Acme".into(),
            total: 2,
            at: 0,
        };
        assert_eq!(steps.next(), "Set up Acme · step 1 of 2");
        assert_eq!(steps.next(), "Set up Acme · step 2 of 2");
    }

    #[test]
    fn an_own_provider_not_installed_is_offered_to_install() {
        let row = install_choice("ollama");
        assert_eq!(row.label, "ollama · not installed");
        assert_eq!(row.value.strip_prefix(INSTALL), Some("ollama"));
        assert!(!row.value.starts_with(NEW) && !row.value.starts_with(OPEN));
    }

    #[test]
    fn a_method_that_reads_a_variable_takes_a_key() {
        const VARS: &[orrery_proto::AuthVar] = &[orrery_proto::AuthVar::secret("ACME_KEY")];
        assert!(takes_a_key(Some(&AuthMethod::api_key(
            "api-key", "Key", VARS
        ))));
        assert!(!takes_a_key(Some(&AuthMethod::oauth("oauth", "Browser"))));
    }

    fn login_def() -> ProviderDef {
        ProviderDef::new(
            "routed",
            "Some Program (experimental)",
            std::sync::Arc::new(
                |_: &ProviderSettings, _: &orrery_ext_api::def::ProviderCtx| {
                    Err(ProviderError::Auth("never built".to_owned()))
                },
            ),
        )
        .with_login_command("some login")
        .with_key_help("https://example.test/install")
    }

    #[test]
    fn a_login_command_draws_its_three_states() {
        let def = login_def();
        let waiting = login_props(&def, "some login", "not logged in · run some login");
        assert_eq!(waiting["title"], "Sign in through Some Program");
        assert_eq!(waiting["step"], "experimental");
        assert_eq!(waiting["command"], "some login");
        assert!(waiting.get("state").is_none());
        assert!(waiting["question"].as_str().unwrap().contains("some login"));

        let missing = login_props(&def, "some login", "Some Program not found · /providers");
        assert_eq!(missing["state"], "error");
        assert_eq!(
            missing["note"],
            "Some Program is not on this machine's search path."
        );
        assert!(
            missing["lead"][0]
                .as_str()
                .unwrap()
                .contains("https://example.test/install")
        );

        let other = login_props(&def, "some login", "no answer in 8s");
        assert_eq!(other["note"], "no answer in 8s");
    }

    #[test]
    fn sign_out_is_the_programs_own_word() {
        assert_eq!(logout_command("some auth login"), "some auth logout");
        assert_eq!(logout_command("sign-me-in"), "sign-me-in");
        assert_eq!(
            own_login_tail(&login_def()),
            "your Some Program login · experimental"
        );
        assert!(
            takes_a_key(None),
            "a provider that lists no method takes a key"
        );
    }
}

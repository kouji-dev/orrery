//! `orrery auth login|logout|status` — the verb the binary already told people
//! to run.
//!
//! # What was wrong
//!
//! `orrery-ext-provider-anthropic::oauth` is a complete RFC 8628 device-code
//! flow: `CredStore`, refresh with a mutex so two passes make one request,
//! `slow_down`, `expired_token`, `access_denied`, logout. Fourteen green tests.
//! And **no entry point from the product**: there was no `Auth` variant in the
//! command tree, so the binary's own message —
//!
//! ```text
//! orrery: sign in first - no credential for the `anthropic` grant:
//!         run `orrery auth login anthropic`
//! ```
//!
//! — named a command that answered `error: unrecognized subcommand 'auth'`.
//! The only working path to a real model was an undocumented
//! `ANTHROPIC_API_KEY`.
//!
//! This module is the entry point, and `tests/auth.rs` drives it through the
//! built binary against a loopback authorization server — no network, no key.
//!
//! # It draws nothing it invented
//!
//! The wait is a [`Surface`] the flow itself emits, printed as it came. One
//! description serves ratatui, Ink, the ADE and `--json`, which is the rule
//! every other surface in this binary follows; a login that hand-rolled its own
//! banner would be the one screen no other client could draw.

use std::sync::Arc;

use async_trait::async_trait;
use orrery_proto::{Surface, SurfaceKind};
use orrery_provider::{AuthCtx, AuthState, ProviderAuth, ProviderError};

use orrery_ext_api::def::ProviderSettings;

use crate::args::{AuthCommand, Cli};
use crate::cmd::layers;
use crate::exit::{Exit, fail};

/// Dispatch an `auth` subcommand.
pub fn dispatch(cli: &Cli, command: &AuthCommand) -> ! {
    match command {
        AuthCommand::Login { provider, auth_url } => {
            login(cli, one_of(provider.as_deref()), auth_url.as_deref())
        }
        AuthCommand::Logout { provider } => logout(cli, one_of(provider.as_deref())),
        AuthCommand::Status { provider } => match provider {
            Some(named) => status(cli, vec![one_of(Some(named))]),
            // With nothing named, every provider that signs in is reported.
            // There is no default to pick: which provider a build has is the
            // build's business, and a hardcoded favourite is how `DEFAULT_GRANT`
            // came to name a vendor in a core crate.
            None => status(cli, signs_in()),
        },
    }
}

/// Every provider this build can sign in to, by id.
///
/// `SIGNS_IN` was a two-element array here, and one of its elements was a
/// constant imported from the facade. It is the registry now: a provider whose
/// `auth` is `Some` can be signed in to, and one whose `auth` is `None` needs
/// no credential — which is not the same as a login that always fails, and is
/// the honest answer for a model on the same machine.
fn signs_in() -> Vec<String> {
    orrery_harness::features::signs_in()
}

/// The provider a verb acts on.
///
/// `orrery auth login nope` used to start a login under a grant called `nope`,
/// which is a command that appears to work and signs nobody in. It is checked
/// against what is registered, and the refusal lists what is.
fn one_of(provider: Option<&str>) -> String {
    let known = signs_in();
    match provider {
        Some(id) if known.iter().any(|k| k == id) => id.to_owned(),
        Some(id) => fail(
            Exit::Usage,
            format!(
                "`{id}` is not a provider this build can sign in to. What it can: {}",
                list(&known)
            ),
        ),
        None => match known.as_slice() {
            [only] => only.clone(),
            _ => fail(
                Exit::Usage,
                format!("name a provider: {}", list(&known)),
            ),
        },
    }
}

/// What is registered, or a sentence saying nothing is.
fn list(known: &[String]) -> String {
    if known.is_empty() {
        "nothing — this build links no provider with a login; a provider is \
         compiled in behind a cargo feature"
            .to_owned()
    } else {
        known.join(", ")
    }
}

/// Sign in, and wait for the person to finish.
fn login(cli: &Cli, id: String, auth_url: Option<&str>) -> ! {
    let auth = auth_for(cli, &id, auth_url);
    let json = layers::wants_json(cli);
    let ctx = Printing { json };
    match runtime().block_on(auth.login(&ctx)) {
        Ok(state) => {
            report(&id, &state, json);
            match state {
                AuthState::Ready { .. } | AuthState::Anonymous => Exit::Ok.exit(),
                // A login that came back anything else did not sign anybody in,
                // whatever it printed.
                _ => Exit::NeedsLogin.exit(),
            }
        }
        Err(e) => fail(Exit::NeedsLogin, e),
    }
}

/// Forget everything about one provider.
fn logout(cli: &Cli, id: String) -> ! {
    let auth = auth_for(cli, &id, None);
    match runtime().block_on(auth.logout()) {
        Ok(()) => {
            if layers::wants_json(cli) {
                println!(
                    "{}",
                    serde_json::json!({ "grant": id, "state": "signed-out" })
                );
            } else {
                println!("signed out of `{id}`");
            }
            Exit::Ok.exit()
        }
        Err(e) => fail(Exit::Kernel, e),
    }
}

/// Where this machine stands, without asking anyone anything.
///
/// Nothing here dials: [`ProviderAuth::state`] reads the grant on disk and the
/// environment behind it, which is what keeps `orrery auth status` a command a
/// person can put in a prompt.
fn status(cli: &Cli, ids: Vec<String>) -> ! {
    if ids.is_empty() {
        fail(
            Exit::Usage,
            format!("nothing to report: {}", list(&ids)),
        );
    }
    let json = layers::wants_json(cli);
    let runtime = runtime();
    let mut code = Exit::Ok;
    for id in &ids {
        let auth = auth_for(cli, id, None);
        match runtime.block_on(auth.state()) {
            Ok(state) => {
                if !matches!(state, AuthState::Ready { .. } | AuthState::Anonymous) {
                    // 5, the same code a turn that needs a login exits with, so
                    // a script asking "can I run?" gets one answer from both.
                    code = Exit::NeedsLogin;
                }
                report(id, &state, json);
            }
            Err(e) => fail(Exit::Kernel, e),
        }
    }
    code.exit()
}

/// The flow for one provider, over the store `orrery auth` and the provider
/// share.
fn auth_for(cli: &Cli, id: &str, auth_url: Option<&str>) -> Arc<dyn ProviderAuth> {
    let workspace = cli.workspace.clone().unwrap_or_else(|| {
        std::env::current_dir().unwrap_or_else(|e| fail(Exit::Usage, format!("no workspace: {e}")))
    });
    let state_dir = cli
        .state_dir
        .clone()
        .unwrap_or_else(|| workspace.join(".orrery"));
    // Each provider builds its own login, and what a person is asked for is the
    // provider's to decide. This used to be a `match` on the grant name with an
    // arm per vendor, which is the same defect one verb over.
    let mut settings = ProviderSettings::new();
    if let Some(auth_url) = auth_url {
        settings = settings.with("auth_url", auth_url);
    }
    orrery_harness::features::named_auth(id, &settings, &state_dir).unwrap_or_else(|e| {
        fail(
            Exit::Usage,
            format!(
                "{e}\n  a provider is compiled in behind a cargo feature: \
                 `cargo build -p orrery-cli --features <provider>`"
            ),
        )
    })
}

/// Print an [`AuthState`] the way the rest of the binary prints things: data on
/// stdout, one object for `--json`.
fn report(grant: &str, state: &AuthState, json: bool) {
    if json {
        let value = match state {
            AuthState::Ready {
                account,
                expires_at,
            } => serde_json::json!({
                "grant": grant, "state": "ready",
                "account": account, "expires_at": expires_at,
            }),
            AuthState::Anonymous => {
                serde_json::json!({ "grant": grant, "state": "anonymous" })
            }
            AuthState::Expired => serde_json::json!({ "grant": grant, "state": "expired" }),
            AuthState::NeedsLogin { reason } => serde_json::json!({
                "grant": grant, "state": "needs-login", "reason": reason,
            }),
            AuthState::Pending {
                user_code,
                verification_uri,
                verification_uri_complete,
                expires_at,
                interval_secs,
            } => serde_json::json!({
                "grant": grant, "state": "pending",
                "user_code": user_code,
                "verification_uri": verification_uri,
                "verification_uri_complete": verification_uri_complete,
                "expires_at": expires_at,
                "interval_secs": interval_secs,
            }),
            // `AuthState` is `#[non_exhaustive]`.
            other => serde_json::json!({ "grant": grant, "state": format!("{other:?}") }),
        };
        println!("{value}");
        return;
    }
    match state {
        AuthState::Ready {
            account,
            expires_at,
        } => {
            let who = account.as_deref().unwrap_or("this machine");
            match expires_at {
                Some(at) => println!("signed in to `{grant}` as {who}, until unix {at}"),
                None => println!("signed in to `{grant}` as {who}"),
            }
        }
        AuthState::Anonymous => println!("`{grant}` needs no credential"),
        AuthState::Expired => {
            println!("the sign-in for `{grant}` has expired: run `orrery auth login {grant}`");
        }
        AuthState::NeedsLogin { reason } => println!("not signed in to `{grant}`: {reason}"),
        AuthState::Pending { user_code, .. } => {
            println!("waiting for `{user_code}` to be entered");
        }
        other => println!("`{grant}`: {other:?}"),
    }
}

/// The terminal's side of a login: draw each step, and answer the ones that
/// are questions.
///
/// # Why this answers at all
///
/// It used to print and return an empty object, which was enough while the
/// only flow was device-code — nobody types anything here, they type it in a
/// browser. The moment a provider offers a *choice* of how to sign in, or asks
/// for a key, an empty answer means "no method was chosen" and the login
/// cannot start.
///
/// So the two surfaces a login actually asks with are answered here, and
/// nothing else is: a [`SurfaceKind::Question`] by its choices, a
/// [`SurfaceKind::Form`] field by field. Anything else is drawn and passed
/// over, which is what [`AuthCtx::notify`] is for.
///
/// **`--json` never prompts.** Its stdout is a stream somebody is parsing and
/// its stdin is usually closed; a prompt there would hang a pipeline. It emits
/// the surface as data and refuses to answer, so the flow fails with a reason
/// instead of blocking forever.
struct Printing {
    json: bool,
}

impl Printing {
    /// Draw a surface, as prose for a person or as data for a parser.
    fn draw(&self, surface: &Surface) {
        use std::io::Write as _;
        match &surface.kind {
            SurfaceKind::Markdown { value, .. } if !self.json => print!("{value}"),
            SurfaceKind::Progress { label, .. } if !self.json => println!("{label}"),
            // `--json` stdout stays parseable: the surface goes out as the
            // object a client would have been handed, not as prose.
            _ => println!(
                "{}",
                serde_json::to_value(surface).unwrap_or(serde_json::Value::Null)
            ),
        }
        let _ = std::io::stdout().flush();
    }

    /// Refuse to prompt, with the reason this driver cannot.
    fn cannot_ask(what: &str) -> ProviderError {
        ProviderError::Auth(format!(
            "there is nobody to ask: {what} needs an answer, and this is `--json`; \
             run `orrery auth login` without `--json` to sign in interactively"
        ))
    }
}

#[async_trait]
impl AuthCtx for Printing {
    async fn ask(&self, surface: Surface) -> Result<serde_json::Value, ProviderError> {
        match &surface.kind {
            SurfaceKind::Question { prompt, choices, .. } if !choices.is_empty() => {
                if self.json {
                    self.draw(&surface);
                    return Err(Self::cannot_ask("a choice of sign-in method"));
                }
                ask_choice(prompt, choices).map(serde_json::Value::String)
            }
            SurfaceKind::Form { fields, .. } => {
                if self.json {
                    self.draw(&surface);
                    return Err(Self::cannot_ask("a form"));
                }
                ask_form(fields)
            }
            _ => {
                self.draw(&surface);
                Ok(serde_json::Value::Object(serde_json::Map::new()))
            }
        }
    }

    /// Told, not asked: draw it and let the flow carry on.
    async fn notify(&self, surface: Surface) {
        self.draw(&surface);
    }
}

/// One of a fixed set, by number or by id.
fn ask_choice(prompt: &str, choices: &[orrery_proto::Choice]) -> Result<String, ProviderError> {
    use std::io::Write as _;
    println!("{prompt}");
    for (at, choice) in choices.iter().enumerate() {
        println!("  {}) {}", at + 1, choice.label);
    }
    // The first is the default because that is the order the provider offered
    // them in, and a person pressing Enter means "the obvious one".
    let default = &choices[0];
    print!("[1-{}, default 1]: ", choices.len());
    let _ = std::io::stdout().flush();

    let line = read_line()?;
    let line = line.trim();
    if line.is_empty() {
        return Ok(default.value.clone());
    }
    if let Ok(n) = line.parse::<usize>() {
        if let Some(choice) = n.checked_sub(1).and_then(|at| choices.get(at)) {
            return Ok(choice.value.clone());
        }
    }
    // A person who typed the id rather than its number meant the id.
    choices
        .iter()
        .find(|c| c.value.eq_ignore_ascii_case(line) || c.label.eq_ignore_ascii_case(line))
        .map(|c| c.value.clone())
        .ok_or_else(|| ProviderError::Auth(format!("`{line}` is not one of the offered answers")))
}

/// Every field of a form, in order, secrets without an echo.
fn ask_form(fields: &[orrery_proto::Field]) -> Result<serde_json::Value, ProviderError> {
    use std::io::Write as _;
    let mut answers = serde_json::Map::new();
    for (at, field) in fields.iter().enumerate() {
        // Which step of how many, so the reader knows the shape of what is
        // coming — the same courtesy the ratatui form widget extends.
        if fields.len() > 1 {
            println!("({} of {})", at + 1, fields.len());
        }
        let secret = matches!(field.kind, orrery_proto::FieldKind::Secret {});
        match &field.default {
            Some(default) if !secret => print!("{} [{default}]: ", field.label),
            _ => print!("{}: ", field.label),
        }
        let _ = std::io::stdout().flush();

        let typed = if secret { read_secret()? } else { read_line()? };
        let typed = typed.trim().to_owned();
        let value = match (typed.is_empty(), &field.default) {
            (true, Some(default)) => default.clone(),
            _ => typed,
        };
        if value.is_empty() && field.required {
            return Err(ProviderError::Auth(format!(
                "`{}` is required and nothing was entered; nothing was stored",
                field.label
            )));
        }
        answers.insert(field.name.clone(), serde_json::Value::String(value));
    }
    Ok(serde_json::Value::Object(answers))
}

/// A line of stdin.
fn read_line() -> Result<String, ProviderError> {
    let mut line = String::new();
    match std::io::stdin().read_line(&mut line) {
        // End of input is a person who cannot answer, not an empty answer.
        Ok(0) => Err(ProviderError::Auth(
            "stdin ended before the question was answered; nothing was stored".to_owned(),
        )),
        Ok(_) => Ok(line),
        Err(e) => Err(ProviderError::Auth(format!(
            "could not read the answer: {e}"
        ))),
    }
}

/// A line of stdin that is never echoed.
///
/// A key pasted into a terminal that echoes it ends up in the scrollback, and
/// in any screen recording — which is the whole reason
/// [`orrery_proto::FieldKind::Secret`] exists. Raw mode is entered for the read
/// and left on every path out, including the error ones.
fn read_secret() -> Result<String, ProviderError> {
    use std::io::IsTerminal as _;

    use crossterm::event::{Event, KeyCode, KeyEvent, KeyModifiers, read};
    use crossterm::terminal::{disable_raw_mode, enable_raw_mode};

    // DEFECT: this read blocked forever when stdin was a pipe. Raw mode is a
    // property of the *console*, so `enable_raw_mode` succeeds even when this
    // process's stdin is `printf ... | orrery auth login`, and `read()` then
    // waits on a terminal event that is never coming. A piped key is already
    // not echoed anywhere, so the plain read is both correct and the only one
    // that terminates.
    if !std::io::stdin().is_terminal() {
        return read_line();
    }

    enable_raw_mode()
        .map_err(|e| ProviderError::Auth(format!("could not read without echoing: {e}")))?;
    let mut typed = String::new();
    let outcome = loop {
        match read() {
            Ok(Event::Key(KeyEvent {
                code, modifiers, ..
            })) => match code {
                KeyCode::Enter => break Ok(typed.clone()),
                KeyCode::Backspace => {
                    typed.pop();
                }
                // Ctrl-C in raw mode is ours to honour: the terminal will not
                // deliver a signal, so a person who cannot get out is stuck.
                KeyCode::Char('c') if modifiers.contains(KeyModifiers::CONTROL) => {
                    break Err(ProviderError::Auth(
                        "cancelled; nothing was stored".to_owned(),
                    ));
                }
                KeyCode::Char(c) => typed.push(c),
                _ => {}
            },
            Ok(_) => {}
            Err(e) => break Err(ProviderError::Auth(format!("could not read the key: {e}"))),
        }
    };
    let _ = disable_raw_mode();
    // The Enter the person pressed was swallowed by raw mode.
    println!();
    outcome
}

/// A runtime for the one async call this command makes.
fn runtime() -> tokio::runtime::Runtime {
    tokio::runtime::Builder::new_multi_thread()
        .enable_all()
        .build()
        .unwrap_or_else(|e| fail(Exit::Kernel, format!("could not start the runtime: {e}")))
}

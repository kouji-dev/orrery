//! This machine's harness providers, for Agent mode's New session dialog
//! (platform plan 09 B).
//!
//! Configuration is the setup (harness decision 0003): the dialog writes
//! nothing of its own. It runs the harness's own CLI, which writes the user
//! layer, `~/.orrery/config.toml`:
//!
//! - [`harness_providers`]: `orrery --json providers` (the kinds this build
//!   has) and `orrery --json config explain providers.default` (whether one is
//!   in use already: the dialog skips its provider step then).
//! - [`harness_provider_set`]: `orrery --json providers add <kind> --use
//!   [--api-key …] [--base-url …] [--model …] [--set reasoning=…]`, which writes
//!   `[providers] default`, `[providers.<kind>] apiKey`, `baseUrl`, `model` and
//!   `reasoning` (harness decision 0049); then reads the keys back through
//!   `config explain` to prove the user layer holds them.
//!
//! The binary is the one the node runs ([`super::harness_bin`]:
//! `ORRERY_HARNESS_BIN`, else `orrery` on PATH), with `HOME` moved to
//! `ORRERY_HARNESS_HOME` when that is set, so a dev ADE writes its own home.
//! When there is no harness at all, every error here starts with
//! `harness_missing:` so the webview can offer the install.

use std::path::Path;

use serde::Serialize;

/// The levels `providers.<name>.reasoning` takes (harness decision 0049).
pub const REASONING: &[&str] = &["off", "low", "medium", "high"];

/// One provider kind this harness build can set up (`orrery --json providers`).
#[derive(Clone, Debug, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct ProviderKind {
    /// The name `providers add` takes: `anthropic`, `ollama`.
    pub id: String,
    pub kind: String,
    pub label: String,
    /// Where its key comes from, in the harness's words.
    pub key: String,
    pub set_up: bool,
    pub in_use: bool,
    /// The environment variables it reads a key from.
    pub reads: Vec<String>,
}

/// What this machine's harness has: the kinds, and the provider in use.
#[derive(Clone, Debug, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct ProvidersState {
    pub kinds: Vec<ProviderKind>,
    /// `[providers] default`, from whichever layer wins.
    pub default: Option<String>,
}

/// What the dialog asks to save.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ProviderAsk {
    pub kind: String,
    /// The key itself, or `$VAR`.
    pub api_key: Option<String>,
    /// `baseUrl`: where an endpoint provider listens.
    pub base_url: Option<String>,
    pub model: Option<String>,
    pub reasoning: Option<String>,
    /// Ask the provider for its models with the key before saving (the CLI's default).
    pub verify: bool,
}

/// What the file holds once saved, read back from it.
#[derive(Clone, Debug, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct ProviderSaved {
    pub default: String,
    pub model: Option<String>,
    pub reasoning: Option<String>,
    /// Whether `apiKey` is in the file (never its value).
    pub has_key: bool,
    /// The user layer's file.
    pub file: String,
}

/// A provider or setup name, as the harness takes one: letters, digits, `-`,
/// `_`; never led by `-`, so it can never read as a flag.
fn is_name(s: &str) -> bool {
    s.chars().next().is_some_and(|c| c.is_ascii_alphanumeric() || c == '_')
        && s.chars().all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
}

fn trimmed(v: Option<&str>) -> Option<&str> {
    v.map(str::trim).filter(|v| !v.is_empty())
}

/// The arguments of `orrery providers add` for `ask`: the provider in use from
/// now on (`--use` writes `[providers] default`), its key, model and reasoning.
pub fn add_args(ask: &ProviderAsk) -> Result<Vec<String>, String> {
    let kind = ask.kind.trim();
    if !is_name(kind) {
        return Err(format!("`{kind}` is not a provider name: letters, digits, `-` and `_`"));
    }
    let mut args: Vec<String> = ["--json", "providers", "add", kind, "--use"].map(str::to_owned).into();
    if let Some(key) = trimmed(ask.api_key.as_deref()) {
        if let Some(var) = key.strip_prefix('$') {
            if !is_name(var) {
                return Err(format!("`{key}` is not a variable: `$` then letters, digits and `_`, e.g. $ANTHROPIC_API_KEY"));
            }
        }
        if key.starts_with('$') {
            args.extend(["--api-key".to_owned(), key.to_owned()]);
        } else if key.contains(['\n', '\r']) {
            return Err("the key must be one line".to_owned());
        } else {
            // A literal key goes in on stdin, never on a command line.
            args.push("--api-key-stdin".to_owned());
        }
    }
    if let Some(url) = trimmed(ask.base_url.as_deref()) {
        if !(url.starts_with("http://") || url.starts_with("https://")) {
            return Err(format!("`{url}` is not an endpoint: it starts with http:// or https://, e.g. http://localhost:8080/v1"));
        }
        args.extend(["--base-url".to_owned(), url.to_owned()]);
    }
    if let Some(model) = trimmed(ask.model.as_deref()) {
        args.extend(["--model".to_owned(), model.to_owned()]);
    }
    if let Some(level) = trimmed(ask.reasoning.as_deref()) {
        if !REASONING.contains(&level) {
            return Err(format!("reasoning is one of {}; `{level}` is not", REASONING.join(", ")));
        }
        args.extend(["--set".to_owned(), format!("reasoning={level}")]);
    }
    if !ask.verify {
        args.push("--no-verify".to_owned());
    }
    Ok(args)
}

/// What goes on the harness's stdin for `add_args(ask)`: the literal key, when
/// there is one (a `$VAR` stays an argument).
pub fn key_stdin(ask: &ProviderAsk) -> Option<String> {
    trimmed(ask.api_key.as_deref()).filter(|k| !k.starts_with('$')).map(|k| format!("{k}\n"))
}

/// `orrery --json config explain <key>`.
pub fn explain_args(key: &str) -> Vec<String> {
    ["--json", "config", "explain", key].map(str::to_owned).into()
}

/// One value of a `config explain --json` answer: the winner, or (with
/// `layer`) what that layer itself holds for the key.
pub fn explained(answer: &serde_json::Value, layer: Option<&str>) -> Option<serde_json::Value> {
    let key = answer["key"].as_str().unwrap_or_default();
    let pick = match layer {
        None => answer.get("winner").filter(|w| !w.is_null())?,
        Some(layer) => answer["contributions"]
            .as_array()?
            .iter()
            .rev()
            .find(|c| c["layer"].as_str() == Some(layer) && c["from"].as_str().is_none_or(|f| f == key))?,
    };
    pick.get("value").filter(|v| !v.is_null()).cloned()
}

/// The NDJSON rows of `orrery --json providers`, the fixture left out (a
/// testing facility, never offered to set up: `orrery providers add` does
/// not list it either).
pub fn parse_kinds(stdout: &str) -> Vec<ProviderKind> {
    let mut out = Vec::new();
    for line in stdout.lines().map(str::trim).filter(|l| l.starts_with('{')) {
        let Ok(v) = serde_json::from_str::<serde_json::Value>(line) else { continue };
        let s = |k: &str| v[k].as_str().unwrap_or_default().to_owned();
        let id = s("id");
        if id.is_empty() || s("kind") == "fixture" {
            continue;
        }
        out.push(ProviderKind {
            kind: s("kind"),
            label: s("label"),
            key: s("key"),
            set_up: v["set_up"].as_bool().unwrap_or(false),
            in_use: v["in_use"].as_bool().unwrap_or(false),
            reads: v["reads"]
                .as_array()
                .map(|a| a.iter().filter_map(|x| x.as_str().map(str::to_owned)).collect())
                .unwrap_or_default(),
            id,
        });
    }
    out
}

/// Prefix a "there is no harness" error so the webview offers the install.
fn missing(why: String) -> String {
    format!("harness_missing: {why}")
}

/// Run the harness CLI with `args`; its stdout, or what it said on stderr.
fn run(bin: &Path, args: &[String]) -> Result<String, String> {
    run_with(bin, args, None)
}

/// The same, with `stdin` written to the child when given.
fn run_with(bin: &Path, args: &[String], stdin: Option<&str>) -> Result<String, String> {
    use std::io::Write;
    let mut cmd = crate::core::proc::cmd(bin);
    if let Some(home) = std::env::var_os("ORRERY_HARNESS_HOME").filter(|v| !v.is_empty()) {
        cmd.env("HOME", &home).env("USERPROFILE", &home).current_dir(&home);
    } else if let Some(home) = super::harness_home() {
        // Never the ADE's own folder: a workspace layer there is not the person's.
        cmd.current_dir(home);
    }
    cmd.args(args)
        .stdin(if stdin.is_some() { std::process::Stdio::piped() } else { std::process::Stdio::null() })
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::piped());
    let mut child = cmd.spawn().map_err(|e| format!("could not run {}: {e}", bin.display()))?;
    if let (Some(text), Some(mut pipe)) = (stdin, child.stdin.take()) {
        pipe.write_all(text.as_bytes()).map_err(|e| format!("could not pass the key to {}: {e}", bin.display()))?;
    }
    let out = child.wait_with_output().map_err(|e| format!("could not run {}: {e}", bin.display()))?;
    if out.status.success() {
        return Ok(String::from_utf8_lossy(&out.stdout).into_owned());
    }
    let said = String::from_utf8_lossy(&out.stderr);
    let lines: Vec<&str> = said.lines().map(str::trim).filter(|l| !l.is_empty()).collect();
    let why = if lines.is_empty() { format!("exited with {}", out.status) } else { lines.join(" · ") };
    Err(format!("`orrery {}`: {why}", args.iter().filter(|a| *a != "--json").cloned().collect::<Vec<_>>().join(" ")))
}

fn explain(bin: &Path, key: &str) -> Result<serde_json::Value, String> {
    let out = run(bin, &explain_args(key))?;
    serde_json::from_str(out.trim()).map_err(|e| format!("`orrery config explain {key}` did not answer JSON: {e}"))
}

fn as_text(v: Option<serde_json::Value>) -> Option<String> {
    v.and_then(|v| v.as_str().map(str::to_owned))
}

fn state() -> Result<ProvidersState, String> {
    let bin = super::harness_bin().map_err(missing)?;
    let kinds = parse_kinds(&run(&bin, &["--json".to_owned(), "providers".to_owned()])?);
    let default = as_text(explained(&explain(&bin, "providers.default")?, None));
    Ok(ProvidersState { kinds, default })
}

fn save(ask: &ProviderAsk) -> Result<ProviderSaved, String> {
    let args = add_args(ask)?;
    let bin = super::harness_bin().map_err(missing)?;
    let said = run_with(&bin, &args, key_stdin(ask).as_deref())?;
    let file = serde_json::from_str::<serde_json::Value>(said.trim())
        .ok()
        .and_then(|v| v["saved"].as_str().map(str::to_owned))
        .unwrap_or_default();
    // Read back: the user layer itself must hold what was asked.
    let kind = ask.kind.trim();
    let user = |key: &str| explain(&bin, key).map(|a| explained(&a, Some("user")));
    let default = as_text(user("providers.default")?).unwrap_or_default();
    if default != kind {
        return Err(format!(
            "`orrery providers add {kind}` returned, but the user config's `providers.default` is `{default}`, not `{kind}`"
        ));
    }
    let model = as_text(user(&format!("providers.{kind}.model"))?);
    if let Some(want) = trimmed(ask.model.as_deref()) {
        if model.as_deref() != Some(want) {
            return Err(format!("the user config does not hold `providers.{kind}.model = \"{want}\"`"));
        }
    }
    let reasoning = as_text(user(&format!("providers.{kind}.reasoning"))?);
    if let Some(want) = trimmed(ask.reasoning.as_deref()) {
        if reasoning.as_deref() != Some(want) {
            return Err(format!("the user config does not hold `providers.{kind}.reasoning = \"{want}\"`"));
        }
    }
    let has_key = user(&format!("providers.{kind}.apiKey"))?.is_some();
    if trimmed(ask.api_key.as_deref()).is_some() && !has_key {
        return Err(format!("the user config does not hold `providers.{kind}.apiKey`"));
    }
    Ok(ProviderSaved { default, model, reasoning, has_key, file })
}

/// This machine's provider kinds and the one in use.
#[tauri::command]
pub async fn harness_providers() -> Result<ProvidersState, String> {
    tauri::async_runtime::spawn_blocking(state).await.map_err(|e| e.to_string())?
}

/// Set up `kind` on this machine and make it the one in use, through the
/// harness CLI; answers what the user config holds afterwards.
#[tauri::command]
pub async fn harness_provider_set(
    kind: String,
    api_key: Option<String>,
    base_url: Option<String>,
    model: Option<String>,
    reasoning: Option<String>,
    verify: Option<bool>,
) -> Result<ProviderSaved, String> {
    let ask = ProviderAsk { kind, api_key, base_url, model, reasoning, verify: verify.unwrap_or(true) };
    tauri::async_runtime::spawn_blocking(move || save(&ask)).await.map_err(|e| e.to_string())?
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ask(kind: &str) -> ProviderAsk {
        ProviderAsk { kind: kind.into(), verify: true, ..ProviderAsk::default() }
    }

    #[test]
    fn a_provider_is_set_up_and_put_in_use_with_its_keys() {
        let a = ProviderAsk {
            api_key: Some("$ANTHROPIC_API_KEY".into()),
            model: Some(" claude-sonnet-4-5 ".into()),
            reasoning: Some("high".into()),
            ..ask("anthropic")
        };
        assert_eq!(
            add_args(&a).unwrap(),
            [
                "--json", "providers", "add", "anthropic", "--use", "--api-key", "$ANTHROPIC_API_KEY", "--model",
                "claude-sonnet-4-5", "--set", "reasoning=high",
            ]
        );
    }

    #[test]
    fn empty_fields_are_left_out_and_no_verify_is_asked_for() {
        let a = ProviderAsk { api_key: Some("  ".into()), model: Some(String::new()), verify: false, ..ask("ollama") };
        assert_eq!(add_args(&a).unwrap(), ["--json", "providers", "add", "ollama", "--use", "--no-verify"]);
    }

    #[test]
    fn a_literal_key_goes_on_stdin_never_on_the_command_line() {
        let a = ProviderAsk { api_key: Some(" sk-abc ".into()), ..ask("openai") };
        let args = add_args(&a).unwrap();
        assert!(args.iter().any(|x| x == "--api-key-stdin"));
        assert!(!args.iter().any(|x| x.contains("sk-abc") || x == "--api-key"));
        assert_eq!(key_stdin(&a).as_deref(), Some("sk-abc\n"));
        let var = ProviderAsk { api_key: Some("$K".into()), ..ask("openai") };
        assert_eq!(key_stdin(&var), None);
        let multi = ProviderAsk { api_key: Some("a\nb".into()), ..ask("openai") };
        assert!(add_args(&multi).is_err());
    }

    #[test]
    fn an_endpoint_goes_in_as_base_url() {
        let a = ProviderAsk { base_url: Some("http://gpu:8000/v1".into()), ..ask("openai-compat") };
        assert!(add_args(&a).unwrap().windows(2).any(|w| w == ["--base-url", "http://gpu:8000/v1"]));
        let bad = ProviderAsk { base_url: Some("gpu:8000".into()), ..ask("openai-compat") };
        assert!(add_args(&bad).unwrap_err().contains("http://"));
    }

    #[test]
    fn bad_names_levels_and_variables_are_refused_with_the_fix() {
        assert!(add_args(&ask("an thropic")).unwrap_err().contains("not a provider name"));
        assert!(add_args(&ask("--use")).is_err());
        let r = ProviderAsk { reasoning: Some("max".into()), ..ask("openai") };
        assert!(add_args(&r).unwrap_err().contains("off, low, medium, high"));
        let v = ProviderAsk { api_key: Some("$MY KEY".into()), ..ask("openai") };
        assert!(add_args(&v).unwrap_err().contains("$ANTHROPIC_API_KEY"));
    }

    #[test]
    fn explain_reads_the_winner_or_one_layer() {
        let a = serde_json::json!({
            "key": "providers.default",
            "winner": { "from": "providers.default", "value": "ollama", "layer": "workspace" },
            "contributions": [
                { "from": "providers.default", "value": "anthropic", "layer": "user", "in_force": false },
                { "from": "providers.default", "value": "ollama", "layer": "workspace", "in_force": true },
            ],
        });
        assert_eq!(explained(&a, None), Some(serde_json::json!("ollama")));
        assert_eq!(explained(&a, Some("user")), Some(serde_json::json!("anthropic")));
        assert_eq!(explained(&a, Some("cli")), None);
        let unset = serde_json::json!({ "key": "providers.default", "winner": null, "contributions": [] });
        assert_eq!(explained(&unset, None), None);
        assert_eq!(explain_args("providers.default"), ["--json", "config", "explain", "providers.default"]);
    }

    #[test]
    fn the_kinds_are_the_list_rows_without_the_fixture() {
        let out = concat!(
            r#"{"id":"anthropic","name":"anthropic","kind":"anthropic","label":"Anthropic","signs_in":false,"reads":["ANTHROPIC_API_KEY"],"key":"none","set_up":false,"in_use":false,"models":0}"#,
            "\n",
            r#"{"id":"fixture","name":"fixture","kind":"fixture","label":"Fixture","reads":[],"key":"not needed","set_up":false,"in_use":false}"#,
            "\nnot json\n",
            r#"{"id":"local","name":"local","kind":"ollama","label":"Ollama","reads":[],"key":"not needed","set_up":true,"in_use":true}"#,
        );
        let kinds = parse_kinds(out);
        assert_eq!(kinds.iter().map(|k| k.id.as_str()).collect::<Vec<_>>(), ["anthropic", "local"]);
        assert_eq!(kinds[0].reads, ["ANTHROPIC_API_KEY"]);
        assert!(kinds[1].in_use && kinds[1].set_up);
    }
}

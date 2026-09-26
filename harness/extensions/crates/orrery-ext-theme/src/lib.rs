//! The worked example of decision 0010: an extension declared by one table,
//! that registers what it offers at runtime.
//!
//! - **State:** `current` (public), the theme in force; `history` (private).
//! - **Actions:** `toggle` (light and dark) and `set { to }`, exposed to agents
//!   (`call_action`), the person and other extensions.
//! - **Command:** `/theme` says the theme in force; `/theme toggle` switches
//!   it. Clients watch `current` (decision 0015) and redraw.
//! - **Parameters:** `[extensions.theme] default = "light" | "dark"`.

#![deny(missing_docs)]
#![forbid(unsafe_code)]

use std::sync::Arc;

use async_trait::async_trait;
use orrery_ext_api::offer::{
    ActionCtx, ActionDef, ActionError, ActionHandler, ExtCtx, RegisterError, Visibility,
};
use orrery_ext_api::{CallCtx, HostError, NativeExtension, ToolDef};
use orrery_proto::{ExtId, Outcome};
use serde_json::{Value, json};

/// The extension's id.
pub const ID: &str = "theme";

const MANIFEST: &str = include_str!("../orrery.toml");

/// The themes it knows.
pub const THEMES: [&str; 2] = ["light", "dark"];

/// Its parameters, from `[extensions.theme]`.
#[derive(Debug, serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Config {
    /// The theme a session starts in.
    #[serde(default = "light")]
    pub default: String,
}

fn light() -> String {
    "light".to_owned()
}

/// The extension.
#[derive(Debug, Default, Clone, Copy)]
pub struct Theme;

struct Toggle;

#[async_trait]
impl ActionHandler for Toggle {
    async fn call(&self, _args: Value, ctx: &ActionCtx) -> Result<Value, ActionError> {
        let now = ctx.state_get("current").unwrap_or_else(|| json!("light"));
        let next = if now == json!("light") { "dark" } else { "light" };
        switch(ctx, next)
    }
}

/// `/theme [toggle]`: say the theme, or switch it.
struct Command;

#[async_trait]
impl ActionHandler for Command {
    async fn call(&self, args: Value, ctx: &ActionCtx) -> Result<Value, ActionError> {
        match args.get("arg").and_then(Value::as_str).map(str::trim).unwrap_or_default() {
            "" => {
                let now = ctx.state_get("current").unwrap_or_else(|| json!("light"));
                Ok(json!(format!("theme: {}", now.as_str().unwrap_or("light"))))
            }
            "toggle" => Toggle.call(json!({}), ctx).await,
            other => Err(ActionError::BadArgument {
                field: "arg".into(),
                message: format!("`{other}`: use `/theme` to see it, `/theme toggle` to switch it"),
            }),
        }
    }
}

struct Set;

#[async_trait]
impl ActionHandler for Set {
    async fn call(&self, args: Value, ctx: &ActionCtx) -> Result<Value, ActionError> {
        // A command passes what was typed as `arg`; an agent passes `to`.
        let to = args
            .get("to")
            .or_else(|| args.get("arg"))
            .and_then(Value::as_str)
            .unwrap_or_default();
        if !THEMES.contains(&to) {
            return Err(ActionError::BadArgument {
                field: "to".into(),
                message: format!("`{to}`: use {}", THEMES.join(" or ")),
            });
        }
        switch(ctx, to)
    }
}

fn switch(ctx: &ActionCtx, to: &str) -> Result<Value, ActionError> {
    let mut history = ctx.state_get("history").unwrap_or_else(|| json!([]));
    if let Some(list) = history.as_array_mut() {
        list.push(json!(to));
    }
    ctx.state_set("history", history)?;
    ctx.state_set("current", json!(to))?;
    Ok(json!(format!("theme is now {to}")))
}

fn activation(message: String) -> HostError {
    HostError::Load {
        ext: ExtId::new(ID).expect("a literal ext id"),
        stage: orrery_proto::LoadStage::Activate,
        message,
    }
}

#[async_trait]
impl NativeExtension for Theme {
    fn manifest(&self) -> &str {
        MANIFEST
    }

    fn manifest_path(&self) -> &str {
        "harness/extensions/crates/orrery-ext-theme/orrery.toml"
    }

    fn tools(&self) -> Vec<ToolDef> {
        Vec::new()
    }

    async fn register(&self, ctx: &ExtCtx) -> Result<(), HostError> {
        // Declared in config.toml, or it offers nothing (decision 0010).
        if !ctx.declared() {
            return Ok(());
        }
        let config: Config = ctx.config().map_err(|e| activation(e.to_string()))?;
        if !THEMES.contains(&config.default.as_str()) {
            return Err(activation(format!(
                "[extensions.theme] default: `{}`: use {}",
                config.default,
                THEMES.join(" or ")
            )));
        }
        let bad = |e: RegisterError| activation(e.to_string());
        ctx.state_shared("current", json!(config.default), Visibility::Public)
            .map_err(bad)?
            .keep();
        ctx.state_private("history", json!([])).map_err(bad)?.keep();
        ctx.expose(
            "toggle",
            ActionDef::new("Switch the theme between light and dark", Arc::new(Toggle)),
        )
        .map_err(bad)?
        .keep();
        ctx.expose(
            "set",
            ActionDef::new("Set the theme", Arc::new(Set)).with_schema(json!({
                "type": "object",
                "properties": { "to": { "type": "string", "enum": THEMES } },
                "required": ["to"]
            })),
        )
        .map_err(bad)?
        .keep();
        // The model is told the theme exists and how to change it.
        ctx.prompt_section(
            "theme",
            format!(
                "The person's theme is {}. To change it, call_action(extension=\"theme\", action=\"toggle\") or action=\"set\" with to=light|dark.",
                config.default
            ),
        )
        .map_err(bad)?
        .keep();
        ctx.expose(
            "command",
            ActionDef::new("Say the theme, or switch it with `toggle`", Arc::new(Command)),
        )
        .map_err(bad)?
        .keep();
        ctx.command("theme", "Say the theme · `toggle` switches light and dark", "command")
        .map_err(bad)?
        .keep();
        Ok(())
    }

    async fn call(&self, tool: &str, _input: Value, _ctx: &CallCtx) -> Result<Outcome, HostError> {
        Err(HostError::NoSuchTool {
            ext: ExtId::new(ID).expect("a literal ext id"),
            tool: tool.to_owned(),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use orrery_ext_api::offer::{Caller, ExtRegistry};

    async fn loaded(params: Value) -> (Arc<ExtRegistry>, Result<(), HostError>) {
        let reg = ExtRegistry::new();
        let ctx = ExtCtx::new(reg.clone(), ID, params);
        let r = Theme.register(&ctx).await;
        (reg, r)
    }

    #[tokio::test]
    async fn it_registers_state_actions_and_a_command_from_one_table() {
        let (reg, r) = loaded(json!({ "default": "dark" })).await;
        r.unwrap();
        let (actions, state, commands) = reg.show(ID).unwrap();
        assert_eq!(actions.len(), 3);
        assert_eq!(state.len(), 2);
        assert_eq!(commands[0].name, "theme");
        let main = Caller::Agent("main".into());
        assert_eq!(reg.state_read(&main, ID, "current").unwrap(), json!("dark"));
        assert!(reg.state_read(&main, ID, "history").is_err(), "private");
    }

    #[tokio::test]
    async fn toggle_and_set_change_the_shared_state() {
        let (reg, _) = loaded(json!({})).await;
        let main = Caller::Agent("main".into());
        let said = reg.call(&main, ID, "toggle", json!({})).await.unwrap();
        assert_eq!(said, json!("theme is now dark"));
        reg.call(&Caller::Person, ID, "set", json!({ "to": "light" }))
            .await
            .unwrap();
        assert_eq!(
            reg.state_read(&Caller::Person, ID, "current").unwrap(),
            json!("light")
        );
        let e = reg
            .call(&Caller::Person, ID, "set", json!({ "to": "pink" }))
            .await
            .unwrap_err();
        assert!(e.to_string().contains("to"), "{e}");
    }

    #[tokio::test]
    async fn a_bad_parameter_fails_at_load_naming_the_key() {
        let (_, r) = loaded(json!({ "default": "pink" })).await;
        assert!(r.unwrap_err().to_string().contains("[extensions.theme] default"));
        let (_, r) = loaded(json!({ "defualt": "dark" })).await;
        assert!(r.unwrap_err().to_string().contains("defualt"));
    }

    #[tokio::test]
    async fn slash_theme_says_the_theme_and_toggle_switches_it() {
        let (reg, _) = loaded(json!({ "default": "dark" })).await;
        let person = Caller::Person;
        let said = reg.call(&person, ID, "command", json!({})).await.unwrap();
        assert_eq!(said, json!("theme: dark"));
        let said = reg.call(&person, ID, "command", json!({ "arg": "toggle" })).await.unwrap();
        assert_eq!(said, json!("theme is now light"));
        assert_eq!(reg.state_read(&person, ID, "current").unwrap(), json!("light"));
        let e = reg.call(&person, ID, "command", json!({ "arg": "pink" })).await.unwrap_err();
        assert!(e.to_string().contains("/theme toggle"), "{e}");
    }

}

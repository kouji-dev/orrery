//! The worked example of decisions 0010 and 0020: an extension declared by
//! one table, that registers what it offers at runtime — state, and tools
//! that carry commands.
//!
//! - **State:** `current` (public), the theme in force; `history` (private).
//!   Clients watch `current` (decision 0016) and redraw.
//! - **Tools** (decision 0020), each reached by the model directly, by a
//!   person through its command, and by other extensions:
//!   - `theme.show`, command `/theme`: says the theme in force;
//!   - `theme.toggle`, command `/theme toggle`: switches light and dark;
//!   - `theme.set { to }`: sets one.
//! - **Parameters:** `[extensions.theme] default = "light" | "dark"`.

#![deny(missing_docs)]
#![forbid(unsafe_code)]

use std::sync::Arc;

use async_trait::async_trait;
use orrery_ext_api::offer::{CallError, ExtCtx, RegisterError, ToolCtx, ToolHandler, Visibility};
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

/// `theme.show` — `/theme`.
struct Show;

#[async_trait]
impl ToolHandler for Show {
    async fn call(&self, _input: Value, ctx: &ToolCtx) -> Result<Value, CallError> {
        let now = ctx.state_get("current").unwrap_or_else(|| json!("light"));
        Ok(json!(format!("theme: {}", now.as_str().unwrap_or("light"))))
    }
}

/// `theme.toggle` — `/theme toggle`.
struct Toggle;

#[async_trait]
impl ToolHandler for Toggle {
    async fn call(&self, _input: Value, ctx: &ToolCtx) -> Result<Value, CallError> {
        let now = ctx.state_get("current").unwrap_or_else(|| json!("light"));
        let next = if now == json!("light") {
            "dark"
        } else {
            "light"
        };
        switch(ctx, next)
    }
}

/// `theme.set { to }`.
struct Set;

#[async_trait]
impl ToolHandler for Set {
    async fn call(&self, input: Value, ctx: &ToolCtx) -> Result<Value, CallError> {
        let to = input.get("to").and_then(Value::as_str).unwrap_or_default();
        if !THEMES.contains(&to) {
            return Err(CallError::BadArgument {
                field: "to".into(),
                message: format!("`{to}`: use {}", THEMES.join(" or ")),
            });
        }
        switch(ctx, to)
    }
}

fn switch(ctx: &ToolCtx, to: &str) -> Result<Value, CallError> {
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
        ctx.tool(
            ToolDef::new("show")
                .described("Say the person's theme: light or dark")
                .with_schema(json!({ "type": "object", "properties": {} }))
                .with_command("theme"),
            Arc::new(Show),
        )
        .map_err(bad)?
        .keep();
        ctx.tool(
            ToolDef::new("toggle")
                .described("Switch the person's theme between light and dark")
                .with_schema(json!({ "type": "object", "properties": {} }))
                .with_command("theme toggle"),
            Arc::new(Toggle),
        )
        .map_err(bad)?
        .keep();
        ctx.tool(
            ToolDef::new("set")
                .described("Set the person's theme")
                .with_schema(json!({
                    "type": "object",
                    "properties": { "to": { "type": "string", "enum": THEMES } },
                    "required": ["to"]
                })),
            Arc::new(Set),
        )
        .map_err(bad)?
        .keep();
        // The model is told the theme exists and how to change it.
        ctx.prompt_section(
            "theme",
            format!(
                "The person's theme is {}. To change it, call the `theme.toggle` tool, or `theme.set` with to=light|dark.",
                config.default
            ),
        )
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
    async fn it_registers_state_and_tools_with_commands_from_one_table() {
        let (reg, r) = loaded(json!({ "default": "dark" })).await;
        r.unwrap();
        let (tools, state, commands) = reg.show(ID).unwrap();
        assert_eq!(
            tools,
            vec!["set".to_owned(), "show".to_owned(), "toggle".to_owned()]
        );
        assert_eq!(state.len(), 2);
        let mut names: Vec<String> = commands.into_iter().map(|c| c.name).collect();
        names.sort();
        assert_eq!(names, vec!["theme".to_owned(), "theme toggle".to_owned()]);
        let main = Caller::Agent("main".into());
        assert_eq!(reg.state_read(&main, ID, "current").unwrap(), json!("dark"));
        assert!(reg.state_read(&main, ID, "history").is_err(), "private");
    }

    #[tokio::test]
    async fn show_toggle_and_set_are_tools() {
        let (reg, _) = loaded(json!({ "default": "dark" })).await;
        let person = Caller::Person;
        assert_eq!(
            reg.call_tool(&person, "theme.show", json!({}))
                .await
                .unwrap(),
            json!("theme: dark")
        );
        let main = Caller::Agent("main".into());
        let said = reg
            .call_tool(&main, "theme.toggle", json!({}))
            .await
            .unwrap();
        assert_eq!(said, json!("theme is now light"));
        reg.call_tool(&person, "theme.set", json!({ "to": "dark" }))
            .await
            .unwrap();
        assert_eq!(
            reg.state_read(&person, ID, "current").unwrap(),
            json!("dark")
        );
        let e = reg
            .call_tool(&person, "theme.set", json!({ "to": "pink" }))
            .await
            .unwrap_err();
        assert!(e.to_string().contains("to"), "{e}");
    }

    #[tokio::test]
    async fn a_bad_parameter_fails_at_load_naming_the_key() {
        let (_, r) = loaded(json!({ "default": "pink" })).await;
        assert!(
            r.unwrap_err()
                .to_string()
                .contains("[extensions.theme] default")
        );
        let (_, r) = loaded(json!({ "defualt": "dark" })).await;
        assert!(r.unwrap_err().to_string().contains("defualt"));
    }
}

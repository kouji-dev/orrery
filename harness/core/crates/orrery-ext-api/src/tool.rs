//! What an extension's tool declares, and what a compiled-in one implements.

use async_trait::async_trait;
use orrery_proto::{Aspect, Outcome, ToolDescriptor};
use serde_json::Value;

use crate::ctx::{CallCtx, ToolBudget};
use crate::error::HostError;

/// One tool, as its extension declares it.
///
/// The `requires` list is the half that makes
/// [`LoadOutcome::Degraded`](orrery_proto::LoadOutcome) mean something: without
/// it, a missing `spawn` grant either fails the whole extension or is only
/// discovered at the first call. With it, the loader knows at load time which
/// tools cannot work and says so in the ledger.
#[derive(Clone, Debug, PartialEq)]
pub struct ToolDef {
    /// The name inside its extension, unqualified.
    pub name: String,
    /// What it does, in the model's context window.
    pub description: String,
    /// JSON Schema for the input. Validated at the dispatch boundary.
    pub input_schema: Value,
    /// Whether the effect is all-or-nothing, and therefore whether the broker
    /// must revert it on cancel.
    pub atomic: bool,
    /// The ceiling this tool declares. Narrows, never widens.
    pub ceiling: Option<ToolBudget>,
    /// The aspects this tool cannot work without.
    pub requires: Vec<Aspect>,
    /// What a person types to call it, without the slash: `theme`,
    /// `theme toggle` (decision 0020). `None`: it has no command.
    pub command: Option<String>,
}

impl ToolDef {
    /// A tool with an open object schema, no ceiling and no requirements.
    #[must_use]
    pub fn new(name: impl Into<String>) -> Self {
        Self {
            name: name.into(),
            description: String::new(),
            input_schema: serde_json::json!({ "type": "object" }),
            atomic: false,
            ceiling: None,
            requires: Vec::new(),
            command: None,
        }
    }

    /// Give it a command: `/<command> <text>` calls it, the text going to its
    /// `arg` field or its one string field (decision 0020).
    #[must_use]
    pub fn with_command(mut self, command: impl Into<String>) -> Self {
        self.command = Some(command.into());
        self
    }

    /// Whether its command is well-formed and its input can take a command's
    /// text.
    ///
    /// # Errors
    ///
    /// What is wrong, naming the tool.
    pub fn check_command(&self) -> Result<(), String> {
        let Some(command) = &self.command else {
            return Ok(());
        };
        orrery_proto::tool::command::check_name(command)
            .and_then(|()| orrery_proto::tool::command::check_schema(&self.input_schema))
            .map_err(|e| format!("tool `{}` has the command `/{command}`, but {e}", self.name))
    }

    /// Set the description the model is shown.
    #[must_use]
    pub fn described(mut self, description: impl Into<String>) -> Self {
        self.description = description.into();
        self
    }

    /// Set the schema validated at the boundary.
    #[must_use]
    pub fn with_schema(mut self, schema: Value) -> Self {
        self.input_schema = schema;
        self
    }

    /// Declare the effect all-or-nothing.
    #[must_use]
    pub fn atomic(mut self, atomic: bool) -> Self {
        self.atomic = atomic;
        self
    }

    /// Declare a ceiling of this tool's own.
    #[must_use]
    pub fn with_ceiling(mut self, ceiling: ToolBudget) -> Self {
        self.ceiling = Some(ceiling);
        self
    }

    /// Declare what this tool cannot work without.
    #[must_use]
    pub fn requiring(mut self, aspects: impl IntoIterator<Item = Aspect>) -> Self {
        self.requires = aspects.into_iter().collect();
        self
    }

    /// What the model is shown, under a fully-qualified name.
    #[must_use]
    pub fn descriptor(&self, qualified: impl Into<String>) -> ToolDescriptor {
        ToolDescriptor {
            name: qualified.into(),
            description: self.description.clone(),
            input_schema: self.input_schema.clone(),
            atomic: self.atomic,
        }
    }
}

/// An extension compiled into the harness behind a cargo feature.
///
/// Translation #14: this is not a privileged path. A `native` extension is
/// reached through the same registry, the same policy check and the same
/// ledger as a child-process one; the only difference is where the code was
/// compiled. Its `manifest` is the same TOML a third party would ship, parsed
/// by the same parser, which is what `native::manifest_is_the_same_shape`
/// asserts.
#[async_trait]
pub trait NativeExtension: Send + Sync {
    /// The extension's `orrery.toml`, usually `include_str!`.
    fn manifest(&self) -> &str;

    /// Where that manifest lives, for error messages.
    fn manifest_path(&self) -> &str {
        "orrery.toml"
    }

    /// What it contributes, in registration order.
    fn tools(&self) -> Vec<ToolDef>;

    /// The providers it contributes. Default: none.
    ///
    /// # Why this is defaulted, and why it exists at all
    ///
    /// `[provides]` has accepted `providers = [...]` since plan 06, and
    /// **nothing read it**. Of the sixteen contribution kinds a manifest can
    /// declare, `tools` was the only one a bundle could actually hand over, so
    /// `ProviderChoice` in `orrery-harness` had to name every vendor itself and
    /// a third party's provider was the one the match had no arm for.
    ///
    /// The default body is what keeps that fix from being a breaking change:
    /// every extension in and out of this tree compiles unchanged, and the
    /// precedent is already set — see [`BrokerFacade`](crate::broker) for a
    /// method added under `orrery-ext/1` the same way.
    ///
    /// A bundle that returns a provider here **must** declare it under
    /// `providers` in its manifest. The load path holds it to that: a
    /// contribution declared and not supplied is reported rather than claimed.
    fn providers(&self) -> Vec<crate::def::ProviderDef> {
        Vec::new()
    }

    /// The extension runtimes it contributes. Default: none.
    ///
    /// A runtime is how a *guest* is started — `node index.mjs`, `python
    /// main.py`. Before this, `orrery-host-rpc` matched on `RuntimeKind` and
    /// hardcoded both the interpreter and the entrypoint filename, so a Deno,
    /// Ruby or JVM host could only masquerade as `process` and write a
    /// `[process]` table. Now it registers, and `runtime = "deno"` resolves
    /// like any other.
    fn runtimes(&self) -> Vec<crate::runtime::RuntimeDef> {
        Vec::new()
    }

    /// The session stores it contributes. Default: none.
    ///
    /// `session` is a singleton *slot* in a manifest — one store per extension
    /// — but a build holds every registered one and configuration names which.
    /// Core kept a `StoreChoice::Sqlite` variant before this, which named a
    /// database engine in a crate that has no business knowing one exists.
    fn stores(&self) -> Vec<crate::def::StoreDef> {
        Vec::new()
    }

    /// The graders it contributes. Default: none.
    ///
    /// Found by `wires_not_encodes`: `graders` has been declarable since plan
    /// 06 and nothing could hold one, so the three first-party graders were
    /// reached by a function in the facade that named their crate outright —
    /// exactly the shape `providers()` exists to remove, one capability over.
    fn graders(&self) -> Vec<crate::def::GraderDef> {
        Vec::new()
    }

    /// The workflow engine it contributes (decision 0009). Default: none.
    fn workflow_engine(&self) -> Option<std::sync::Arc<dyn crate::workflow::WorkflowEngine>> {
        None
    }

    /// Anything that has to happen before the first call. The default is
    /// nothing, which is what most bundles need.
    async fn activate(&self) -> Result<(), HostError> {
        Ok(())
    }

    /// Register what it offers at runtime — state, actions, commands — through
    /// `ctx` (decision 0010). Called once after [`NativeExtension::activate`];
    /// everything registered is undone when the extension unloads. Default:
    /// nothing, so every existing extension compiles unchanged.
    async fn register(&self, ctx: &crate::offer::ExtCtx) -> Result<(), HostError> {
        let _ = ctx;
        Ok(())
    }

    /// Run one of its tools.
    ///
    /// A refusal is `Ok(Outcome::Denied)`. An `Err` means the harness itself
    /// could not carry the call.
    async fn call(&self, tool: &str, input: Value, ctx: &CallCtx) -> Result<Outcome, HostError>;

    /// Anything that has to happen before the instance is dropped.
    async fn deactivate(&self) -> Result<(), HostError> {
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn a_command_is_checked_against_the_name_and_the_input() {
        let ok = ToolDef::new("spawn")
            .with_schema(json!({ "type": "object", "properties": { "task": { "type": "string" } }, "required": ["task"] }))
            .with_command("agents run");
        assert!(ok.check_command().is_ok());
        assert!(
            ToolDef::new("show")
                .with_command("theme")
                .check_command()
                .is_ok(),
            "no input at all"
        );
        let bad_name = ToolDef::new("x").with_command("Theme");
        assert!(bad_name.check_command().unwrap_err().contains("tool `x`"));
        let two = ToolDef::new("y")
            .with_schema(json!({ "type": "object", "properties": { "a": { "type": "string" }, "b": { "type": "string" } } }))
            .with_command("y");
        assert!(two.check_command().unwrap_err().contains("`arg`"));
        assert!(
            ToolDef::new("z").check_command().is_ok(),
            "no command, nothing to check"
        );
    }
}

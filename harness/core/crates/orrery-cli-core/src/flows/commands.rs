//! Commands as contributions: a [`Command`] trait, and a [`CommandRegistry`]
//! every command a person can type is registered in.
//!
//! # Why a registry
//!
//! Three things need the same list: dispatch (`/providers` runs its flow),
//! `/help` (what can be typed), and the composer (completion as you type, and
//! each command's arguments once you have typed its name). A `match` in one
//! place and a constant in each client is three lists that drift; a registry
//! is one. The host publishes its [`CommandRegistry::specs`] with the banner,
//! so a client completes and hints from what the host will actually run —
//! including a command registered later, which no client has to learn.
//!
//! Registering one is implementing [`Command`] and calling
//! [`CommandRegistry::register`]; the flow machinery ([`Flows`]) is what a
//! command's [`Command::run`] is handed to ask its questions with.

use std::sync::Arc;

use async_trait::async_trait;

use super::{FlowError, Flows};

/// One thing a person can type.
#[async_trait]
pub trait Command: Send + Sync {
    /// What is typed, with its sigil: `/model`, or `!` for the shell.
    fn name(&self) -> &'static str;

    /// Other spellings that run it.
    fn aliases(&self) -> &'static [&'static str] {
        &[]
    }

    /// Its arguments, as a usage hint: `[provider]`, `<command>`, `add | remove`.
    fn args(&self) -> &'static str {
        ""
    }

    /// What it does, in one line.
    fn summary(&self) -> &'static str;

    /// Run it. `arg` is whatever followed the name, trimmed, if anything.
    ///
    /// # Errors
    ///
    /// [`FlowError`], said to the person as the run's error.
    async fn run(&self, flows: &Flows, arg: Option<&str>) -> Result<String, FlowError>;
}

/// Every command, in the order `/help` and completion list them.
#[derive(Clone, Default)]
pub struct CommandRegistry {
    commands: Vec<Arc<dyn Command>>,
}

impl std::fmt::Debug for CommandRegistry {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_list()
            .entries(self.commands.iter().map(|c| c.name()))
            .finish()
    }
}

impl CommandRegistry {
    /// The commands this build ships.
    #[must_use]
    pub fn builtin() -> Self {
        let mut registry = Self::default();
        registry.register(Arc::new(New));
        registry.register(Arc::new(Resume));
        registry.register(Arc::new(Model));
        registry.register(Arc::new(Providers));
        registry.register(Arc::new(Mcp));
        registry.register(Arc::new(Skills));
        registry.register(Arc::new(Compact));
        registry.register(Arc::new(ContextView));
        registry.register(Arc::new(Profile));
        registry.register(Arc::new(Shell));
        registry.register(Arc::new(Handoff));
        registry.register(Arc::new(Extensions));
        registry.register(Arc::new(Ps));
        registry.register(Arc::new(Ui));
        registry.register(Arc::new(Mods));
        registry.register(Arc::new(Ext));
        registry.register(Arc::new(Help));
        registry.register(Arc::new(Quit));
        registry
    }

    /// Add one. A command with a name already taken replaces the old one.
    pub fn register(&mut self, command: Arc<dyn Command>) {
        self.commands.retain(|c| c.name() != command.name());
        self.commands.push(command);
    }

    /// The command a typed name runs, by name or alias, with or without its
    /// sigil.
    #[must_use]
    pub fn find(&self, typed: &str) -> Option<Arc<dyn Command>> {
        let bare = typed.trim_start_matches('/');
        self.commands
            .iter()
            .find(|c| {
                c.name().trim_start_matches('/') == bare
                    || c.aliases().contains(&bare)
                    // The shell is typed `!`, and asked for as `shell`.
                    || (c.name() == "!" && bare == "shell")
            })
            .cloned()
    }

    /// Every command, in order.
    pub fn iter(&self) -> impl Iterator<Item = &Arc<dyn Command>> {
        self.commands.iter()
    }

    /// What a client needs to complete and hint: name, arguments, summary.
    /// The input node carries it (decision 0002).
    #[must_use]
    pub fn specs(&self) -> Vec<orrery_proto::CommandSpec> {
        self.commands
            .iter()
            .map(|c| orrery_proto::CommandSpec {
                name: c.name().to_owned(),
                args: c.args().to_owned(),
                summary: c.summary().to_owned(),
            })
            .collect()
    }

    /// `/help`: every command, its arguments and what it does.
    #[must_use]
    pub fn help(&self) -> String {
        let mut out = String::from("Type a message to talk to the model, or:\n\n");
        for c in &self.commands {
            let usage = match (c.name(), c.args()) {
                ("!", args) => format!("!{args}"),
                (name, "") => name.to_owned(),
                (name, args) => format!("{name} {args}"),
            };
            out.push_str(&format!("- `{usage}` — {}\n", c.summary()));
        }
        out.push_str("- `Esc` — close a question, or stop a turn · `^D` — quit\n");
        out
    }
}

struct New;
#[async_trait]
impl Command for New {
    fn name(&self) -> &'static str {
        "/new"
    }
    fn aliases(&self) -> &'static [&'static str] {
        &["clear"]
    }
    fn summary(&self) -> &'static str {
        "start a fresh conversation: same model, no history"
    }
    async fn run(&self, flows: &Flows, _arg: Option<&str>) -> Result<String, FlowError> {
        flows.new_conversation().await
    }
}

struct Resume;
#[async_trait]
impl Command for Resume {
    fn name(&self) -> &'static str {
        "/resume"
    }
    fn args(&self) -> &'static str {
        "[id]"
    }
    fn summary(&self) -> &'static str {
        "carry on another session of this workspace: pick one, or name its id"
    }
    async fn run(&self, flows: &Flows, arg: Option<&str>) -> Result<String, FlowError> {
        flows.resume(arg).await
    }
}

struct Model;
#[async_trait]
impl Command for Model {
    fn name(&self) -> &'static str {
        "/model"
    }
    fn aliases(&self) -> &'static [&'static str] {
        &["models"]
    }
    fn args(&self) -> &'static str {
        "[provider]"
    }
    fn summary(&self) -> &'static str {
        "switch the model, across every provider you set up"
    }
    async fn run(&self, flows: &Flows, arg: Option<&str>) -> Result<String, FlowError> {
        flows.model(arg).await
    }
}

struct Providers;
#[async_trait]
impl Command for Providers {
    fn name(&self) -> &'static str {
        "/providers"
    }
    fn args(&self) -> &'static str {
        "[name]"
    }
    fn summary(&self) -> &'static str {
        "set a provider up, change its key, endpoint or models, or remove it"
    }
    async fn run(&self, flows: &Flows, arg: Option<&str>) -> Result<String, FlowError> {
        flows.providers(arg).await
    }
}

struct Mcp;
#[async_trait]
impl Command for Mcp {
    fn name(&self) -> &'static str {
        "/mcp"
    }
    fn args(&self) -> &'static str {
        "[add | remove <name> | resources | read <server> <uri>]"
    }
    fn summary(&self) -> &'static str {
        "the MCP servers, adding or removing one, and reading what they offer"
    }
    async fn run(&self, flows: &Flows, arg: Option<&str>) -> Result<String, FlowError> {
        flows.mcp(arg).await
    }
}

struct Skills;
#[async_trait]
impl Command for Skills {
    fn name(&self) -> &'static str {
        "/skills"
    }
    fn aliases(&self) -> &'static [&'static str] {
        &["skill"]
    }
    fn args(&self) -> &'static str {
        "[add]"
    }
    fn summary(&self) -> &'static str {
        "the skills the model is given, and adding one"
    }
    async fn run(&self, flows: &Flows, arg: Option<&str>) -> Result<String, FlowError> {
        flows.skills(arg).await
    }
}

struct Compact;
#[async_trait]
impl Command for Compact {
    fn name(&self) -> &'static str {
        "/compact"
    }
    fn args(&self) -> &'static str {
        "[N] [prompt]"
    }
    fn summary(&self) -> &'static str {
        "summarise the conversation so far: N recent turns stay, and your prompt steers it"
    }
    async fn run(&self, flows: &Flows, arg: Option<&str>) -> Result<String, FlowError> {
        flows.compact(arg).await
    }
}

struct ContextView;
#[async_trait]
impl Command for ContextView {
    fn name(&self) -> &'static str {
        "/context"
    }
    fn summary(&self) -> &'static str {
        "what fills the context window, by part"
    }
    async fn run(&self, flows: &Flows, arg: Option<&str>) -> Result<String, FlowError> {
        flows.context(arg).await
    }
}

struct Profile;
#[async_trait]
impl Command for Profile {
    fn name(&self) -> &'static str {
        "/profile"
    }
    fn args(&self) -> &'static str {
        "[new | edit <name> | use <name>]"
    }
    fn summary(&self) -> &'static str {
        "the profiles, and writing one"
    }
    async fn run(&self, flows: &Flows, arg: Option<&str>) -> Result<String, FlowError> {
        flows.profile(arg).await
    }
}

struct Extensions;
#[async_trait]
impl Command for Extensions {
    fn name(&self) -> &'static str {
        "/extensions"
    }
    fn args(&self) -> &'static str {
        "[reload]"
    }
    fn summary(&self) -> &'static str {
        "the extensions and their processes, live; reload attaches what was installed"
    }
    /// On a screen the host opens the live list instead (`control`). Down a
    /// pipe, the same table is one command away. `reload` is the same on both.
    async fn run(&self, flows: &Flows, arg: Option<&str>) -> Result<String, FlowError> {
        match arg.map(str::trim) {
            Some("reload") => return flows.reload_extensions().await,
            Some(other) => {
                return Err(FlowError::Said(format!(
                    "`/extensions {other}` is not a command: `/extensions` opens the list, `/extensions reload` attaches what was installed"
                )));
            }
            None => {}
        }
        Ok(
            "`orrery ext list` prints the extensions; `orrery ext ps` the processes.
"
            .to_owned(),
        )
    }
}

struct Ps;
#[async_trait]
impl Command for Ps {
    fn name(&self) -> &'static str {
        "/ps"
    }
    fn summary(&self) -> &'static str {
        "the extensions' processes, live: state, memory, CPU, restarts"
    }
    /// On a screen the host opens the list on its processes (`control`).
    async fn run(&self, _flows: &Flows, _arg: Option<&str>) -> Result<String, FlowError> {
        Ok("`orrery ext ps` prints the processes.\n".to_owned())
    }
}

struct Ui;
#[async_trait]
impl Command for Ui {
    fn name(&self) -> &'static str {
        "/ui"
    }
    fn args(&self) -> &'static str {
        "[move <id> <placement> | hide <id> | save <id>]"
    }
    fn summary(&self) -> &'static str {
        "what is placed on screen, and moving, hiding or keeping one (written to config)"
    }
    async fn run(&self, flows: &Flows, arg: Option<&str>) -> Result<String, FlowError> {
        flows.ui(arg).await
    }
}

struct Mods;
#[async_trait]
impl Command for Mods {
    fn name(&self) -> &'static str {
        "/mods:create"
    }
    fn args(&self) -> &'static str {
        "[what it shows]"
    }
    fn summary(&self) -> &'static str {
        "make a mod with the agent: what it shows, where, a sketch to confirm, then its file (decisions 0128, 0130)"
    }
    /// `/mods:create` is the session's: it loads the `create-mod` skill (`control`).
    async fn run(&self, _flows: &Flows, _arg: Option<&str>) -> Result<String, FlowError> {
        Ok("`/mods:create` makes a mod with the agent: it asks what it shows and where, sketches it for you to confirm, then writes its file and says where. `/mods:create <what it shows>` starts from your words.
".to_owned())
    }
}

struct Ext;
#[async_trait]
impl Command for Ext {
    fn name(&self) -> &'static str {
        "/ext"
    }
    fn args(&self) -> &'static str {
        "restart <id>"
    }
    fn summary(&self) -> &'static str {
        "restart a stopped extension: what it placed is live again"
    }
    async fn run(&self, flows: &Flows, arg: Option<&str>) -> Result<String, FlowError> {
        flows.ext(arg).await
    }
}

struct Shell;
#[async_trait]
impl Command for Shell {
    fn name(&self) -> &'static str {
        "!"
    }
    fn args(&self) -> &'static str {
        "<command>"
    }
    fn summary(&self) -> &'static str {
        "run a shell command; its output goes with your next message"
    }
    async fn run(&self, flows: &Flows, arg: Option<&str>) -> Result<String, FlowError> {
        flows.shell(arg).await
    }
}

struct Handoff;
#[async_trait]
impl Command for Handoff {
    fn name(&self) -> &'static str {
        "/handoff"
    }
    fn args(&self) -> &'static str {
        "[machine] [include | skip]"
    }
    fn summary(&self) -> &'static str {
        "move this session to another machine, with its uncommitted work"
    }
    async fn run(&self, flows: &Flows, arg: Option<&str>) -> Result<String, FlowError> {
        flows.handoff(arg).await
    }
}

struct Help;
#[async_trait]
impl Command for Help {
    fn name(&self) -> &'static str {
        "/help"
    }
    fn aliases(&self) -> &'static [&'static str] {
        &["?"]
    }
    fn summary(&self) -> &'static str {
        "what you can type"
    }
    async fn run(&self, flows: &Flows, _arg: Option<&str>) -> Result<String, FlowError> {
        Ok(flows.commands.help())
    }
}

struct Quit;
#[async_trait]
impl Command for Quit {
    fn name(&self) -> &'static str {
        "/quit"
    }
    fn aliases(&self) -> &'static [&'static str] {
        &["exit"]
    }
    fn summary(&self) -> &'static str {
        "leave"
    }
    /// A client leaves by itself; this is what one that did not gets told.
    async fn run(&self, _flows: &Flows, _arg: Option<&str>) -> Result<String, FlowError> {
        Ok("Close the client to leave: `^D`, or end its input.\n".to_owned())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_name_an_alias_and_the_shell_all_find_their_command() {
        let registry = CommandRegistry::builtin();
        assert_eq!(
            registry.find("/extensions").map(|c| c.name()),
            Some("/extensions")
        );
        assert_eq!(
            registry.find("extensions").map(|c| c.name()),
            Some("/extensions")
        );
        assert_eq!(registry.find("/ps").map(|c| c.name()), Some("/ps"));
        assert_eq!(registry.find("/ps").map(|c| c.name()), Some("/ps"));
        assert_eq!(registry.find("/model").map(|c| c.name()), Some("/model"));
        assert_eq!(registry.find("resume").map(|c| c.args()), Some("[id]"));
        assert_eq!(registry.find("models").map(|c| c.name()), Some("/model"));
        assert_eq!(registry.find("shell").map(|c| c.name()), Some("!"));
        assert!(registry.find("/nope").is_none());
        assert_eq!(
            registry.find("/compact").map(|c| c.args()),
            Some("[N] [prompt]")
        );
        assert_eq!(
            registry.find("/context").map(|c| c.name()),
            Some("/context")
        );
    }

    #[test]
    fn specs_carry_what_a_composer_hints() {
        let specs = CommandRegistry::builtin().specs();
        let providers = specs
            .iter()
            .find(|s| s.name == "/providers")
            .expect("registered");
        assert_eq!(providers.args, "[name]");
        assert!(providers.summary.contains("provider"));
        assert!(
            !specs
                .iter()
                .any(|s| s.name == "/login" || s.name == "/logout"),
            "`/providers` is the one entry point (decision 0003)"
        );
    }

    #[test]
    fn registering_a_name_again_replaces_it() {
        struct Mine;
        #[async_trait]
        impl Command for Mine {
            fn name(&self) -> &'static str {
                "/help"
            }
            fn summary(&self) -> &'static str {
                "mine"
            }
            async fn run(&self, _: &Flows, _: Option<&str>) -> Result<String, FlowError> {
                Ok(String::new())
            }
        }
        let mut registry = CommandRegistry::builtin();
        let before = registry.iter().count();
        registry.register(Arc::new(Mine));
        assert_eq!(registry.iter().count(), before);
        assert_eq!(registry.find("/help").map(|c| c.summary()), Some("mine"));
        assert!(registry.help().contains("mine"));
    }
}

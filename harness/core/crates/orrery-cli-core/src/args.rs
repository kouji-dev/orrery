//! The clap tree. Every command in `17-cli.md` is present from phase 0; the
//! ones that have not landed yet exit 2 naming their plan file.

use clap::{Parser, Subcommand, ValueEnum};

/// One binary that starts a kernel, attaches a renderer, and explains itself.
#[derive(Debug, Parser)]
#[command(
    name = "orrery",
    version,
    long_version = crate::style::long_version(),
    // Written here: clap would take this library crate's description, and `orrery --help` opens with it.
    about = "The orrery command tree. Links no renderer: the facade registers them.",
    long_about = None,
    // `--help`, `--version` and every usage error come from clap rather than
    // from this crate, so they need telling. See `style::clap_styles`.
    styles = crate::style::clap_styles()
)]
pub struct Cli {
    /// Which profile to resolve.
    #[arg(long, global = true, value_name = "NAME")]
    pub profile: Option<String>,

    /// The project root. Defaults to the first folder holding `.git`, walking
    /// up from the current directory, else the current directory.
    #[arg(long, global = true, value_name = "PATH")]
    pub workspace: Option<std::path::PathBuf>,

    /// Where the session started: relative paths and `bash` run from here.
    /// Worked out at start, never a flag.
    #[arg(skip)]
    pub cwd: Option<std::path::PathBuf>,

    /// Whether `--workspace` was written rather than found.
    #[arg(skip)]
    pub workspace_named: bool,

    /// Replace the base system prompt, for this run.
    #[arg(long, global = true, value_name = "TEXT")]
    pub system_prompt: Option<String>,

    /// Add to the base system prompt, for this run.
    #[arg(long, global = true, value_name = "TEXT")]
    pub append_system_prompt: Option<String>,

    /// Which client renders. Drawing on a tty, events otherwise; `--ui <id>`
    /// names any client this build registered or a `[ui.<id>]` table describes
    // Not a `ValueEnum`, on purpose: the set is open, and `--ui` no longer has
    // a fixed list to print. A closed one is exactly how a third-party client
    // came to be unselectable without editing core (`19-extension-seams.md`
    // task C); an id nothing registered is answered by listing what is.
    #[arg(long, global = true, value_name = "UI")]
    pub ui: Option<String>,

    /// Shorthand for `--ui json`.
    #[arg(long, global = true, conflicts_with = "ui")]
    pub json: bool,

    /// What an `ask` rule does: `once` asks the person (default at a terminal),
    /// `always` allows, `never` denies (default under `run`). Overrides the
    /// profile's `consent`, within the managed clamp.
    #[arg(long, global = true, value_name = "MODE")]
    pub consent: Option<Consent>,

    /// Log level on stderr. Never mixed into `--json` stdout. Repeatable.
    #[arg(short = 'v', global = true, action = clap::ArgAction::Count)]
    pub verbose: u8,

    /// Where the model comes from, as `<id>:<model>[@<url>]`. The ids are
    /// whatever this build registered, and naming one it has not lists them —
    /// `--provider ? run -p x` is the quickest way to ask. Only `fixture:`
    /// repeats, one stream per pass, the last repeating. Without it, a
    /// `[provider]` table decides.
    //
    // This help **does not enumerate the ids**, and that is the point. It used
    // to, and it was the third hand-kept copy of the same table: `FORMS` in
    // `cmd/mod.rs`, a `match` in `orrery-harness::config`, and this. All three
    // drifted the same way — none of them ever learned `gemini`, so the help
    // advertised a provider the build could not select and stayed silent about
    // one it could. The other two collapsed into the registry in plan 19 task
    // B4; this one cannot, because clap wants a `&'static str` and what is
    // registered is only known at runtime. So it says where to ask instead of
    // guessing, which is the one answer that cannot go stale.
    #[arg(long, global = true, value_name = "SPEC")]
    pub provider: Vec<String>,

    /// Where the session database lives. Defaults to `<workspace>/.orrery`.
    #[arg(long, global = true, value_name = "PATH")]
    pub state_dir: Option<std::path::PathBuf>,

    /// Continue this workspace's latest session: its conversation, and a run
    /// the last process was cut off in, agents and all (decision 0011).
    #[arg(long = "continue", global = true, conflicts_with = "resume")]
    pub continue_session: bool,

    /// Continue the session with this id, or an unambiguous prefix of it
    /// (`orrery session list` shows them).
    #[arg(long, global = true, value_name = "ID")]
    pub resume: Option<String>,

    /// Stop the main agent after this many model passes in a run. Unset:
    /// no limit (decision 0029). Same as `[budget] maxTurns`.
    #[arg(long, global = true, value_name = "N", value_parser = clap::value_parser!(u32).range(1..))]
    pub max_turns: Option<u32>,

    /// Stop the main agent once a run has cost this many US dollars
    /// (`--budget 3.5` is $3.50), priced from the provider's usage. Unset: no
    /// limit. Same as `[budget] maxUsd`.
    #[arg(long, global = true, value_name = "USD", value_parser = parse_usd)]
    pub budget: Option<u64>,

    /// How hard the model thinks in this run: `off`, `low`, `medium` or `high`. Overrides `[providers.<name>] reasoning` for the provider in use; the file is not changed
    // The values are in the text, not clap's list: `hide_possible_values`
    // keeps the help one line, and a wrong value still lists them.
    #[arg(
        long,
        global = true,
        value_name = "LEVEL",
        hide_possible_values = true,
        value_parser = clap::builder::PossibleValuesParser::new(orrery_ext_api::def::Reasoning::CHOICES.iter().copied())
    )]
    pub reasoning: Option<String>,

    /// Open the interactive session and send this as its first message, like typing it and pressing enter
    //
    // A flag, not a positional `orrery "<prompt>"`: with a positional, a
    // one-word prompt that is a subcommand's name (`orrery install`) runs the
    // subcommand, and a typo'd subcommand (`orrery instal`) opens a TUI and
    // sends the typo to the model instead of failing (tests/cli.rs,
    // `a_typo_is_not_an_interactive_session`). `-i`/`--prompt-interactive` is
    // Gemini CLI's spelling of the same thing.
    #[arg(short = 'i', long, value_name = "PROMPT")]
    pub prompt_interactive: Option<String>,

    /// The command to run. With none, start an interactive session.
    #[command(subcommand)]
    pub command: Option<Command>,
}

/// `orrery node …`.
#[derive(Debug, Subcommand)]
pub enum NodeCommand {
    /// Start this machine's node in the background, if it is not running.
    Up {
        /// Also start it at every login: a scheduled task on Windows, a
        /// systemd user unit on Linux, a launchd agent on macOS.
        #[arg(long)]
        install: bool,
        /// Where its HTTP listener binds. Loopback on a random port when
        /// unset; anything else takes clients with a token only.
        #[arg(long, value_name = "ADDR")]
        listen: Option<String>,
    },
    /// Stop this machine's node.
    Down {
        /// Also stop it starting at login.
        #[arg(long)]
        uninstall: bool,
    },
    /// Whether the node runs, where, and the sessions it holds. `--json`
    /// for a script.
    Status,
    /// The nodes this machine knows, their ids, whether each runs, and which
    /// is the default. `--json` for a script.
    List,
    /// Print the default node's id, or make `<ID>` the default: the node a
    /// command reaches when neither `--node` nor `ORRERY_NODE_ID` names one
    /// (`node.default` in config.toml).
    Default {
        /// The node's id, as `orrery node list` shows it.
        #[arg(value_name = "ID")]
        id: Option<String>,
    },
    /// Issue a token a client on another machine attaches with.
    Token {
        /// Who it is for, as it will be named in the node's records.
        #[arg(long, value_name = "NAME", default_value = "client")]
        name: String,
    },
    /// Enrol this machine with Orrery Cloud through a relay: a device code
    /// to approve in the web app, then the node dials the relay whenever it
    /// runs, and takes its configuration from the cloud.
    Join {
        /// The relay, `https://relay.example` (it says where its cloud is).
        #[arg(value_name = "RELAY")]
        relay: Option<String>,
        /// The control plane, when the relay should not be asked.
        #[arg(long, value_name = "URL")]
        cloud: Option<String>,
        /// What to call this machine in the web app. Its host name otherwise.
        #[arg(long, value_name = "NAME")]
        name: Option<String>,
        /// A join file (`ORRERY_CLOUD_URL`, `ORRERY_RELAY_URL`,
        /// `ORRERY_JOIN_TOKEN`, and `ORRERY_JOIN_KIND=machine` for a token
        /// the desktop app got, else a cloud instance's): no device code.
        #[arg(long, value_name = "PATH")]
        env_file: Option<std::path::PathBuf>,
        /// Pair again with a new node key, even when this machine already
        /// joined that Cloud.
        #[arg(long)]
        force: bool,
        /// Do not start the node or register it to start at login
        /// (`ORRERY_NO_AUTOSTART=1` does the same).
        #[arg(long)]
        no_autostart: bool,
    },
    /// Leave the relay this machine joined: forget its enrolment, stop the
    /// node and its start at login. To reach it over SSH instead (decision 0161).
    Leave,
    /// Run the node in the foreground: what `up` starts, and what a service
    /// runs.
    Run {
        /// Where its HTTP listener binds.
        #[arg(long, value_name = "ADDR")]
        listen: Option<String>,
    },
    /// Tell the node what the agent in one of its terminals is doing: what
    /// an agent CLI's hooks run (decision 0151). Prints nothing; outside a
    /// node's terminal it does nothing.
    Notify {
        /// The terminal: `$ORRERY_TERMINAL`, which the node gives every
        /// terminal's process, when unset.
        #[arg(long, value_name = "ID")]
        terminal: Option<String>,
        /// What it is doing.
        #[arg(long, value_enum)]
        state: AgentState,
        /// With `--state needs-you`: what it asks, so the desktop app can answer it
        /// (decision 0173). `permission`: the launcher's `answers.permission`.
        #[arg(long, value_enum)]
        ask: Option<AskKind>,
        /// The question's words (the node keeps 300 characters).
        #[arg(long, value_name = "TEXT")]
        text: Option<String>,
        /// Read the hook's JSON from stdin (at most 1 MiB, half a second) and
        /// take its words: `message` for `--ask` when `--text` is not given,
        /// `prompt` and `tool_name` with `working`, `last_assistant_message`
        /// with `done`.
        #[arg(long)]
        stdin: bool,
    },
    /// Tell the node which tool the agent in one of its terminals is about to
    /// ask a permission for: what an agent CLI's hook runs before its prompt
    /// (decision 0216). Reads `tool_name` from the hook's JSON on stdin (at
    /// most 1 MiB, half a second). Prints nothing and exits 0, so it decides
    /// nothing for the CLI; outside a node's terminal it does nothing.
    Asking {
        /// The terminal: `$ORRERY_TERMINAL` when unset.
        #[arg(long, value_name = "ID")]
        terminal: Option<String>,
        /// The tools whose prompt the launcher's `answers.permission` keys
        /// answer, compared whole. Only those get Allow and Deny.
        #[arg(long, value_name = "NAMES", value_delimiter = ',', required = true)]
        tools: Vec<String>,
    },
}

/// What `orrery node notify --ask` takes.
#[derive(Debug, Clone, Copy, PartialEq, Eq, ValueEnum)]
pub enum AskKind {
    /// A permission prompt the CLI shows.
    Permission,
}

/// `orrery machine …`.
#[derive(Debug, Subcommand)]
pub enum MachineCommand {
    /// Save a machine: `[machines.<name>] ssh` in your `config-ade.toml`,
    /// after checking `ssh <address> orrery --version` answers.
    Add {
        /// What to call it in the desktop app: letters, digits, `-` and `_`.
        #[arg(value_name = "NAME")]
        name: String,
        /// What `ssh` takes: `me@box`, a `Host` from your SSH config, or
        /// `ssh://me@box:2222`.
        #[arg(value_name = "SSH-ADDRESS")]
        ssh: String,
        /// Save it even when the check fails. A machine that answers is
        /// still refused when it joined a relay (decision 0161 §2).
        #[arg(long)]
        no_check: bool,
    },
    /// The machines, from your file and the workspace's. `--json` for a script.
    List,
    /// Forget a machine: its `[machines.<name>]` leaves your file.
    Remove {
        /// Its name.
        #[arg(value_name = "NAME")]
        name: String,
    },
}

/// `orrery ade …`.
#[derive(Debug, Subcommand)]
pub enum AdeCommand {
    /// Bring the old ADE's (or cmux's) projects and agents into your
    /// `config-ade.toml` (decisions 0159, 0176). Reads their files only;
    /// running it again brings what is new. `--json` for a script.
    Import {
        /// Count what would come over, and change nothing.
        #[arg(long, conflicts_with = "skip")]
        check: bool,
        /// The old ADE's `orrery.db`, or cmux's `session-*.json`, when it is
        /// not in its usual place.
        #[arg(long, value_name = "FILE")]
        from: Option<std::path::PathBuf>,
        /// Bring nothing, and record the no: the desktop app stops asking.
        #[arg(long)]
        skip: bool,
        /// The app to bring them from (decision 0176): the old ADE, or cmux
        /// (macOS; `--from` reads its saved file on any system).
        #[arg(long, value_enum, default_value_t = ImportSource::OldAde)]
        source: ImportSource,
    },
}

/// What `orrery ade import --source` takes.
#[derive(Debug, Clone, Copy, PartialEq, Eq, ValueEnum)]
pub enum ImportSource {
    /// The old ADE's `orrery.db`.
    OldAde,
    /// cmux's saved session file.
    Cmux,
}

/// What `orrery node notify --state` takes.
#[derive(Debug, Clone, Copy, PartialEq, Eq, ValueEnum)]
pub enum AgentState {
    /// At work.
    Working,
    /// Waiting for the person: a permission, a question.
    NeedsYou,
    /// Finished; waiting for the next prompt.
    Done,
    /// Its reply failed (an API error): it needs the person, and asks nothing.
    Failed,
}

impl AgentState {
    /// The wire's word.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            AgentState::Working => "working",
            AgentState::NeedsYou | AgentState::Failed => "needs-you",
            AgentState::Done => "done",
        }
    }
}

/// `--budget 3.5` → 3 500 000 micro-USD.
fn parse_usd(s: &str) -> Result<u64, String> {
    let usd: f64 = s
        .trim()
        .trim_start_matches('$')
        .parse()
        .map_err(|_| format!("`{s}` is not an amount in dollars, e.g. --budget 3.5"))?;
    if !usd.is_finite() || usd <= 0.0 {
        return Err(format!(
            "`{s}`: a budget is more than $0, e.g. --budget 3.5"
        ));
    }
    Ok((usd * 1_000_000.0).round() as u64)
}

/// When the harness asks before acting.
#[derive(Debug, Clone, Copy, PartialEq, Eq, ValueEnum)]
pub enum Consent {
    /// Never ask: every `ask` rule is allowed. Once your rules name commands,
    /// one they do not name is refused.
    Always,
    /// Ask the person; `allow always` and `deny always` are remembered for
    /// the session. The default at a terminal.
    Once,
    /// Never ask: deny instead, so CI cannot hang. The default under `run`.
    Never,
}

impl From<Consent> for orrery_policy::ConsentMode {
    fn from(value: Consent) -> Self {
        match value {
            Consent::Always => Self::Always,
            Consent::Once => Self::Ask,
            Consent::Never => Self::Never,
        }
    }
}

/// `--until`: a command line that is not blank.
fn parse_until(text: &str) -> Result<String, String> {
    if text.trim().is_empty() {
        return Err("give the command that says the work is done, e.g. \"cargo test\"".to_owned());
    }
    Ok(text.to_owned())
}

/// The top-level command tree.
#[derive(Debug, Subcommand)]
pub enum Command {
    /// Run one turn, print the final text, and exit.
    Run {
        /// The prompt.
        #[arg(short = 'p', long, value_name = "PROMPT")]
        prompt: String,
        /// A file to send with the prompt: a text file goes inline, an image
        /// as an image where the model reads them. Repeatable; up to 5 MB a
        /// file, 10 MB in all.
        #[arg(long, value_name = "PATH")]
        attach: Vec<std::path::PathBuf>,
        /// Go on until this command passes: it runs after each answer, and a
        /// failure is sent back to the agent. Exit 0 once it passes, 1 when it
        /// never does. Example: --until "cargo test"
        #[arg(long, value_name = "COMMAND", value_parser = parse_until)]
        until: Option<String>,
        /// How many times `--until` runs its command before giving up.
        #[arg(long, value_name = "N", default_value_t = 10, requires = "until", value_parser = clap::value_parser!(u32).range(1..))]
        tries: u32,
    },
    /// Start a kernel, print its endpoint, and keep running without a client.
    Serve {
        /// The address or pipe name to listen on.
        #[arg(long, value_name = "ADDR")]
        listen: Option<String>,
    },
    /// Serve the Agent Client Protocol on stdin and stdout, for an editor
    /// (Zed, JetBrains). The editor starts it; you do not.
    Acp,
    /// Attach a renderer to a running kernel.
    ///
    /// At a terminal, with nothing to submit, it is the whole TUI on that
    /// session: drawing, typing, answering consent. Otherwise it watches one
    /// run and exits.
    ///
    /// A session of the desktop app opens by its name, live, as it is there.
    /// Ctrl+Q (`attach.leave` in your config.toml) leaves it running.
    Attach {
        /// Where to attach. Nothing: this machine's node, its first
        /// session. `<name>`: a session of the app on this machine.
        /// `<session>` or `new`: that session on this machine's
        /// node. `<machine>/<session>`: another machine, through the relay
        /// (`orrery login` first); `<machine>/<name>` also over SSH
        /// (`orrery machine add`). `http(s)://[token@]host:port`: a node's or
        /// `serve`'s listener, over its WebSocket `/ws`
        /// (`?session=<name|id|new>` picks one). `ws(s)://...`: a WebSocket as given, e.g.
        /// `wss://<relay>/client/<machine>/<session>`. `pipe:<name>`: a
        /// pipe. Anything with `://` is an endpoint, never a machine.
        #[arg(value_name = "TARGET")]
        endpoint: Option<String>,
        /// The token the node issued this client (`orrery node token`). Not
        /// needed on the node's own machine. Also `$ORRERY_NODE_TOKEN`.
        #[arg(long, value_name = "TOKEN")]
        token: Option<String>,
        /// Replay from this sequence number instead of the start.
        #[arg(long, value_name = "SEQ")]
        since: Option<u64>,
        /// Submit one turn after attaching, and render it.
        #[arg(long, short = 'p', value_name = "PROMPT")]
        submit: Option<String>,
        /// List what runs there and can be opened, and exit: on this machine,
        /// on `<machine>/`, or at a node's URL.
        #[arg(long, conflicts_with_all = ["since", "submit"])]
        list: bool,
    },
    /// Sign in to Orrery Cloud with a device code, to reach your other
    /// machines through the relay (`orrery attach <machine>/<session>`).
    Login {
        /// The relay, `https://relay.example` (it says where its cloud is).
        #[arg(value_name = "RELAY")]
        relay: String,
        /// The control plane, when the relay should not be asked.
        #[arg(long, value_name = "URL")]
        cloud: Option<String>,
        /// What to call this client in the web app.
        #[arg(long, value_name = "NAME")]
        name: Option<String>,
    },
    /// Forget this terminal's Orrery Cloud sign-in.
    Logout,
    /// The machines on your account, and whether each is online. `--json`
    /// for a script.
    Machines,
    /// The other computers the desktop app reaches over SSH: `[machines.<name>]` in
    /// `config-ade.toml` (decision 0146 §5).
    Machine {
        /// What to do.
        #[command(subcommand)]
        command: MachineCommand,
    },
    /// The desktop app's saved setup, which Orrery Desktop reads. `orrery ade import` brings it over.
    Ade {
        /// What to do.
        #[command(subcommand)]
        command: AdeCommand,
    },
    /// The sessions on your machines, from Orrery Cloud. `--json` for a
    /// script.
    Sessions,
    /// Move a session to another machine on your Orrery Cloud account, with
    /// its uncommitted work (platform decision 0014). Prints each step;
    /// `--json` prints them as lines and the move last.
    Handoff {
        /// The session's id (`orrery sessions` lists them).
        #[arg(value_name = "SESSION")]
        session: String,
        /// The machine to move it to: its name or id (`orrery machines`).
        #[arg(long, value_name = "MACHINE")]
        to: String,
        /// Move the untracked files too, without asking.
        #[arg(long, conflicts_with = "skip_untracked")]
        include_untracked: bool,
        /// Leave the untracked files on this machine.
        #[arg(long)]
        skip_untracked: bool,
    },
    /// This machine's node: the long-running kernel that holds its sessions.
    #[command(args_conflicts_with_subcommands = true)]
    Node {
        /// Carry one connection between stdin and stdout and this machine's
        /// running node: how the desktop app reaches a machine over SSH
        /// (`ssh <host> orrery node --stdio`, decision 0146 §5).
        #[arg(long)]
        stdio: bool,
        /// With `--stdio`: carry it to another machine of your account through
        /// the relay instead, by its name or id (`orrery machines`, decision 0161).
        #[arg(long, value_name = "MACHINE", requires = "stdio")]
        machine: Option<String>,
        /// What to do with it.
        #[command(subcommand)]
        command: Option<NodeCommand>,
    },
    /// Re-emit a stored session as events, so any renderer can draw any past session.
    Replay {
        /// The session id.
        #[arg(value_name = "SESSION")]
        session: String,
    },
    /// Inspect stored sessions.
    Session {
        /// What to do with them.
        #[command(subcommand)]
        command: SessionCommand,
    },
    /// What fills a session's context window, by part.
    Context {
        /// The session id. Defaults to the latest.
        #[arg(value_name = "SESSION")]
        session: Option<String>,
    },
    /// Install an extension. A bare name is looked up in Orrery's extension list.
    ///
    /// Six source forms, disambiguated by prefix: `name`, `name@1.2.0`,
    /// `github:owner/repo[#id][@version]` (or a `https://github.com/…` URL: its
    /// release zips), another git URL, `npm:<name>`, and a path — `./path`,
    /// `../path`, `file:path` or an absolute one. One of Orrery's own installs
    /// from its release at this Orrery's version.
    Install {
        /// What to install.
        #[arg(value_name = "SOURCE")]
        source: String,
        /// Which layer to install into. Defaults to the user layer.
        ///
        /// Spelled `--to` rather than `--workspace` because `--workspace <PATH>`
        /// is already a global flag naming the workspace root.
        #[arg(long = "to", value_name = "LAYER")]
        to: Option<Layer>,
        /// Shorthand for `--to user`.
        #[arg(long, conflicts_with = "to")]
        user: bool,
        /// Symlink a local path instead of copying it: the development loop.
        #[arg(long)]
        link: bool,
        /// Grant everything the extension asks for without asking.
        #[arg(long)]
        yes: bool,
        /// Replace an existing install rather than refusing.
        #[arg(long)]
        force: bool,
        /// An index file to resolve bare names against: an `extensions.json` list or a signed `index.toml`.
        #[arg(long, value_name = "PATH")]
        index: Option<std::path::PathBuf>,
    },
    /// Remove an installed extension.
    Remove {
        /// The extension name.
        #[arg(value_name = "NAME")]
        name: String,
        /// Which layer to remove it from. Without it, being installed at two
        /// layers is a question rather than a guess.
        #[arg(long = "from", value_name = "LAYER")]
        from: Option<Layer>,
        /// Shorthand for `--from user`.
        #[arg(long, conflicts_with = "from")]
        user: bool,
        /// Also delete its `[extensions.<name>]` table from your user
        /// `config.toml`. Without it the table is kept, so installing it
        /// again picks its settings back up.
        #[arg(long = "purge-config")]
        purge_config: bool,
    },
    /// Author a signed registry index: the pin set an organisation enforces.
    ///
    /// The other side of `[registry] unpinned = "refuse"`. Offline: the
    /// packages come from the same mirror directory an install stages from.
    Registry {
        /// What to do with an index.
        #[command(subcommand)]
        command: RegistryCommand,
    },
    /// Inspect and manage extensions.
    Ext {
        /// What to do with them.
        #[command(subcommand)]
        command: ExtCommand,
    },
    /// Build your own client from our libraries (decision 0093).
    Client {
        /// What to do.
        #[command(subcommand)]
        command: ClientCommand,
    },
    /// Work on components: draw one headless, the way the TUI draws it.
    Ui {
        /// What to do.
        #[command(subcommand)]
        command: UiCommand,
    },
    /// Explain a permission decision.
    Permissions {
        /// What to explain.
        #[command(subcommand)]
        command: PermissionsCommand,
    },
    /// Explain resolved configuration.
    Config {
        /// What to explain.
        #[command(subcommand)]
        command: ConfigCommand,
    },
    /// Decide whether a workspace's own configuration and code may load.
    Trust {
        /// What to do about it.
        #[command(subcommand)]
        command: TrustCommand,
    },
    /// Write a starter configuration into the workspace.
    Init {
        /// Which profile to scaffold.
        #[arg(long, value_name = "NAME")]
        profile: Option<String>,
    },
    /// Import configuration from another harness.
    Import {
        /// The harness to import from, by registered id. An open string
        /// rather than a closed enum: what can be imported from is a
        /// registry lookup, and `orrery import` lists the ids it holds.
        #[arg(long = "from", value_name = "HARNESS")]
        from: Option<String>,
    },
    /// Inspect the MCP servers this workspace declares.
    Mcp {
        /// What to do with them.
        #[command(subcommand)]
        command: McpCommand,
    },
    /// The model providers: what this build can talk to, what is set up,
    /// and setting one up.
    ///
    /// Bare `orrery providers` lists every provider kind and every setup,
    /// with where its key comes from. Everything `add` and `remove` do is a
    /// key in `~/.orrery/config.toml` a person could write by hand, and
    /// `/providers` in a session writes the same keys.
    Providers {
        /// What to do; bare `orrery providers` lists.
        #[command(subcommand)]
        command: Option<ProvidersCommand>,
        /// Accepted and ignored: listing is what bare `orrery providers`
        /// does. Here because it is the spelling people reach for.
        #[arg(long, hide = true)]
        list: bool,
    },
    /// List every model the providers you set up serve, in one list.
    ///
    /// Each provider is asked at once, under a timeout; one that is down is a
    /// row that says why. `/model` in the interactive client shows the same
    /// list.
    Models {
        /// What to do; bare `orrery models` lists.
        #[command(subcommand)]
        command: Option<ModelsCommand>,
    },
    /// The profiles the layers define; `default` is always one (decision 0060).
    Profile {
        /// What to do with them.
        #[command(subcommand)]
        command: ProfileCommand,
    },
    /// Inspect the skills the discovery pass found, and install Orrery's own
    /// skill for the agent CLIs on this machine.
    Skills {
        /// What to do with them.
        #[command(subcommand)]
        command: SkillsCommand,
    },
    /// The app's and its extensions' exposed actions: list, show and run
    /// them from a session's terminal (decision 0188).
    Command {
        /// What to do.
        #[command(subcommand)]
        command: CommandCommand,
    },
    /// Check and run declared workflows.
    Workflow {
        /// What to do with one.
        #[command(subcommand)]
        command: WorkflowCommand,
    },
    /// Run, compare and replay evaluation suites.
    Eval {
        /// What to do.
        #[command(subcommand)]
        command: EvalCommand,
    },
    /// Query the decision ledger: what was asked, what was decided, and which
    /// rule decided it.
    Ledger {
        /// Only this session's stream. Without it, every session in the state
        /// directory, oldest first.
        #[arg(long, value_name = "ID")]
        session: Option<String>,
        /// Only decisions by this subject: `agent`, `ext:<id>`, `agent:<name>`.
        #[arg(long, value_name = "SUBJECT")]
        subject: Option<String>,
        /// Only decisions naming this rule, by id or by the text it was
        /// written as.
        #[arg(long, value_name = "RULE")]
        rule: Option<String>,
        /// Only one stream. Without it, every stream that carries a decision:
        /// what was loaded and what was refused as well as what was allowed.
        #[arg(long, value_name = "STREAM")]
        stream: Option<StreamName>,
        /// Show at most this many, counted from the end.
        #[arg(long, short = 'n', value_name = "N")]
        limit: Option<usize>,
    },
    /// Query the telemetry stream: model requests and routing decisions.
    Telemetry {
        /// Only this session's stream.
        #[arg(long, value_name = "ID")]
        session: Option<String>,
        /// Show at most this many, counted from the end.
        #[arg(long, short = 'n', value_name = "N")]
        limit: Option<usize>,
    },
}

/// One of the three audit streams, as `--stream` spells it.
///
/// `orrery ledger` reads both decision streams by default. This narrows it to
/// one, which is the question an operator asks about **retention** — the three
/// streams are separate files with separate retention — rather than about what
/// happened.
#[derive(Debug, Clone, Copy, PartialEq, Eq, ValueEnum)]
pub enum StreamName {
    /// What loaded, what degraded and what was refused.
    Load,
    /// Decisions, calls and consent. The evidence stream.
    Audit,
    /// Counts and timings. Also `orrery telemetry`.
    Telemetry,
}

impl From<StreamName> for orrery_audit::layer::Stream {
    fn from(name: StreamName) -> Self {
        match name {
            StreamName::Load => orrery_audit::layer::Stream::Load,
            StreamName::Audit => orrery_audit::layer::Stream::Audit,
            StreamName::Telemetry => orrery_audit::layer::Stream::Telemetry,
        }
    }
}

/// `orrery session ...`
#[derive(Debug, Subcommand)]
pub enum SessionCommand {
    /// List stored sessions.
    List,
    /// Show one session.
    Show {
        /// The session id.
        #[arg(value_name = "ID")]
        id: String,
        /// Show a sub-agent's own thread instead of the main one, e.g.
        /// `--agent dir-finder-1` (decision 0030).
        #[arg(long, value_name = "AGENT")]
        agent: Option<String>,
    },
    /// Summarise a session's history now, as `/compact` does. The original
    /// turns stay in the session.
    Compact {
        /// The session id.
        #[arg(value_name = "ID")]
        id: String,
        /// How many recent turns stay word for word.
        #[arg(long, value_name = "N")]
        keep: Option<u32>,
        /// Steers the summary, and goes in the top until the next compaction.
        #[arg(long, value_name = "TEXT")]
        prompt: Option<String>,
    },
    /// Delete one session. History cannot be reconstructed, so this asks first.
    Rm {
        /// The session id.
        #[arg(value_name = "ID")]
        id: String,
        /// Skip the confirmation. Required in non-interactive use.
        #[arg(long)]
        yes: bool,
    },
}

/// Which configuration layer an install lands in.
#[derive(Debug, Clone, Copy, PartialEq, Eq, ValueEnum)]
pub enum Layer {
    /// `~/.orrery/extensions/<id>/`. Personal, and available in every project.
    User,
    /// `<workspace>/.orrery/extensions/<id>/`. Committed with the repository.
    Workspace,
}

/// `orrery client ...`
#[derive(Debug, Subcommand)]
pub enum ClientCommand {
    /// Scaffold your own client in `./<NAME>`: a project on our client
    /// library with one example component, its `orrery.toml` and a README.
    New {
        /// Which library to build on.
        #[arg(long, value_enum)]
        from: ClientFrom,
        /// The folder, crate, executable and client id: lowercase letters,
        /// digits and dashes.
        #[arg(value_name = "NAME")]
        name: String,
    },
}

/// `orrery ui ...`
#[derive(Debug, Subcommand)]
pub enum UiCommand {
    /// Draw a component headless, as the TUI draws it, and print it. Checks
    /// it the way the host does: structure, schema, binding, actions.
    Preview {
        /// A structure JSON file, `<ext>.<name>` from an installed extension,
        /// or an `orrery.toml` (with `--name`).
        #[arg(value_name = "COMPONENT")]
        component: String,
        /// The component's name in the `orrery.toml` given as COMPONENT.
        #[arg(long, value_name = "NAME")]
        name: Option<String>,
        /// A JSON file with its data. Without it the data is `{}`.
        #[arg(long, value_name = "FILE")]
        data: Option<std::path::PathBuf>,
        /// Columns to draw at.
        #[arg(long, default_value_t = 80, value_parser = clap::value_parser!(u16).range(20..=500))]
        width: u16,
        /// No colour: glyphs carry their word, as the TUI's mono theme.
        #[arg(long)]
        mono: bool,
        /// Also write a conformance scenario for this component and data.
        #[arg(long, value_name = "FILE")]
        fixture: Option<std::path::PathBuf>,
        /// "Now" in epoch milliseconds, for `relative` and date formats.
        #[arg(long, value_name = "MS")]
        now: Option<i64>,
    },
}

/// The libraries a client is built from.
#[derive(Debug, Clone, Copy, PartialEq, Eq, ValueEnum)]
pub enum ClientFrom {
    /// `orrery-client-ratatui`, in Rust. The Ink library is retired
    /// (decision 0154).
    Ratatui,
}

/// `orrery ext ...`
///
/// The everyday actions — install and remove — are bare top-level verbs
/// (`orrery install`, `orrery remove`). What stays here is what is not
/// everyday.
#[derive(Debug, Subcommand)]
pub enum ExtCommand {
    /// Every installed extension: its runtime, state, and live memory, CPU,
    /// uptime and restarts when a node runs. `--json` for a script.
    List {
        /// Redraw in place every second (at a terminal). With `--json`, one
        /// JSON line per tick.
        #[arg(long)]
        watch: bool,
    },
    /// Every extension, installed or not: what is installed here merged with
    /// the list (`extensions.json`), each marked installed, available or
    /// update. Offline, the cached list, said so. `--json` for a script.
    Browse {
        /// Only rows matching these words: id, description, author,
        /// keywords and kinds.
        query: Option<String>,
        /// Only the extensions the list has a newer version of. Built-ins
        /// update with Orrery, never here.
        #[arg(long)]
        updates: bool,
        /// Only this kind: client, provider, session-store, tools, commands,
        /// ui, agents or agent (an ACP agent).
        #[arg(long, value_name = "KIND")]
        kind: Option<String>,
        /// Only extensions with this keyword.
        #[arg(long, value_name = "TAG")]
        tag: Option<String>,
        /// Order: `name` (installed first, the default), `added` or
        /// `updated` (newest first; undated last).
        #[arg(long, value_name = "ORDER", value_parser = ["name", "added", "updated"])]
        sort: Option<String>,
    },
    /// Every process: the kernel's and each extension's, with memory, CPU,
    /// uptime and the extensions it hosts. `--json` and `--watch` as `list`.
    Ps {
        /// Redraw in place every second (at a terminal).
        #[arg(long)]
        watch: bool,
    },
    /// What one extension registered at runtime: tools, actions, state,
    /// commands (decision 0010).
    Show {
        /// The extension's id.
        name: String,
    },
    /// Run an extension's tests against the mock broker, with no model and no network.
    Test {
        /// An extension's name, or a path written as one: `./dir`, `../dir`,
        /// an absolute path, or an `orrery.toml`. Anything else is a name,
        /// whatever the current directory happens to hold. Defaults to the
        /// workspace directory.
        #[arg(value_name = "NAME|PATH")]
        path: Option<std::path::PathBuf>,
    },
    /// Check an extension folder without installing or linking it: the
    /// manifest, its grants, the files it names and what `ext pack` would
    /// leave out. Every problem is listed with its fix; exits 1 on any.
    /// `--json` for a script.
    Check {
        /// The folder holding `orrery.toml`, or the file. Defaults to the
        /// current directory.
        #[arg(value_name = "DIR", default_value = ".")]
        dir: std::path::PathBuf,
    },
    /// Check an extension folder's `orrery.toml` and write its release zip
    /// (`<id>-<version>[-<target>]-<lang>.zip`, decision 0104). It only packs:
    /// nothing is built or uploaded.
    Pack {
        /// The folder holding `orrery.toml` and the program. Defaults to the
        /// current directory.
        #[arg(value_name = "DIR", default_value = ".")]
        dir: std::path::PathBuf,
        /// Which `[lang.<name>]` to pack. Defaults to the first (compiled, then
        /// node, then python).
        #[arg(long, value_name = "NAME")]
        lang: Option<String>,
        /// A compiled language's target triple; defaults to this machine's.
        /// Refused for a language that has one zip for every platform.
        #[arg(long, value_name = "TRIPLE")]
        target: Option<String>,
        /// Where the zip is written.
        #[arg(long, value_name = "DIR", default_value = ".")]
        out: std::path::PathBuf,
    },
    /// Link an extension folder into this home instead of copying it, to work
    /// on it: checked and asked like `orrery install`, listed `dev`. A view
    /// with `rust = "<crate>"` is built for wasm32-wasip2 first.
    /// `--off <id>` removes the link and leaves the folder alone.
    Dev {
        /// The folder holding `orrery.toml`.
        #[arg(value_name = "PATH", required_unless_present_any = ["off", "rebuild"])]
        path: Option<std::path::PathBuf>,
        /// Unlink this extension; its folder is not touched.
        #[arg(long, value_name = "ID", conflicts_with_all = ["path", "rebuild"])]
        off: Option<String>,
        /// Build a linked extension's Rust views again, without linking: the
        /// desktop app reloads a changed `.wasm`. A failed build keeps the last good one.
        #[arg(long, value_name = "ID", conflicts_with = "path")]
        rebuild: Option<String>,
        /// Grant everything it asks for without asking.
        #[arg(long, short = 'y')]
        yes: bool,
    },
    /// Scaffold an extension in `./<NAME>`: a manifest, one tool, a test and a
    /// README; with `--view`, a Workspace extension with one view instead.
    New {
        /// The extension's id, and the folder it is written to.
        #[arg(value_name = "NAME")]
        name: String,
        /// The language it is written in.
        #[arg(long, value_name = "LANG", default_value = "node", value_parser = ["node", "rust", "python"])]
        lang: String,
        /// One view for the desktop app, in Rust (a WebAssembly component) or TSX.
        #[arg(long, value_name = "LANG", value_parser = ["rust", "tsx"], conflicts_with = "lang")]
        view: Option<String>,
    },
}

/// `orrery registry ...`
///
/// Section 8 phase 8 asks an admin to pin a version set. Until these landed
/// there was no way to **make** one: the binary could verify a signed index and
/// could not produce a signed index. Everything here is local; nothing fetches.
#[derive(Debug, Subcommand)]
pub enum RegistryCommand {
    /// Make a signing key and an empty index to fill.
    Init {
        /// Where the index goes.
        #[arg(long, value_name = "PATH")]
        index: std::path::PathBuf,
        /// Where the signing key goes. Defaults to `signing-key.toml` beside
        /// the index. **It is a secret**; the public half is printed.
        #[arg(long, value_name = "PATH")]
        key: Option<std::path::PathBuf>,
        /// How signatures name the key.
        #[arg(long = "key-id", value_name = "ID", default_value = "managed")]
        key_id: String,
        /// When the index stops being accepted, RFC 3339 UTC. Defaults to a
        /// year out: an index nobody maintains should eventually expire.
        #[arg(long, value_name = "INSTANT")]
        expires: Option<String>,
    },
    /// Pin one version, by staging it the way an install will.
    Add {
        /// The index to extend.
        #[arg(long, value_name = "PATH")]
        index: std::path::PathBuf,
        /// The extension's namespace.
        #[arg(long, value_name = "ID")]
        id: String,
        /// The exact version. Not a range: a range is not a pin.
        #[arg(long, value_name = "VERSION")]
        version: String,
        /// Where the bytes come from: `crates-io:<name>` (also spelled
        /// `crate:<name>`, as `orrery install` writes it), `npm:<name>` or
        /// `url:<url>`. Three of the one source vocabulary — the three whose
        /// bytes an index can hash. The registry indexes; it does not host.
        #[arg(long, value_name = "SOURCE")]
        source: String,
    },
    /// Sign every pin and then the document.
    Sign {
        /// The index to sign.
        #[arg(long, value_name = "PATH")]
        index: std::path::PathBuf,
        /// The signing key `init` wrote.
        #[arg(long, value_name = "PATH")]
        key: std::path::PathBuf,
    },
    /// Check an index back, the way an install checks it.
    Verify {
        /// The index to check.
        #[arg(long, value_name = "PATH")]
        index: std::path::PathBuf,
        /// The public key, as hex. Without it, the managed layer's.
        #[arg(long, value_name = "HEX")]
        key: Option<String>,
    },
}

/// `orrery providers ...`
#[derive(Debug, Subcommand)]
pub enum ProvidersCommand {
    /// Every provider kind and every setup (the default).
    List,
    /// Set a provider up, or change one that is: the same keys `/providers`
    /// writes to `~/.orrery/config.toml`.
    ///
    /// One of Orrery's own providers that is not installed yet is installed
    /// first, after its consent, as `/extensions` installs it.
    ///
    /// The key is checked by asking the provider for its models before
    /// anything is saved; a refused key or an endpoint nobody answers at
    /// saves nothing.
    Add {
        /// The provider, as `orrery providers` lists it: `gemini`, `ollama`.
        #[arg(value_name = "KIND")]
        kind: String,
        /// A name for this setup, for a second one of the same provider
        /// (`[providers.<name>] kind = "<kind>"`). Defaults to the kind.
        #[arg(long, value_name = "NAME")]
        name: Option<String>,
        /// Where it listens (`baseUrl`), when not the provider's own.
        #[arg(long = "base-url", value_name = "URL")]
        base_url: Option<String>,
        /// Its key (`apiKey`): the key itself, or `$VAR` to read it from that
        /// environment variable so the file never holds it.
        #[arg(long = "api-key", value_name = "KEY|$VAR")]
        api_key: Option<String>,
        /// Read the key (`apiKey`) from stdin, one line, so it never shows on
        /// a command line or in a process list.
        #[arg(long = "api-key-stdin", conflicts_with = "api_key")]
        api_key_stdin: bool,
        /// The model to use with it (`model`).
        #[arg(long, value_name = "MODEL")]
        model: Option<String>,
        /// Also make it the one in use.
        #[arg(long = "use")]
        use_it: bool,
        /// A setting the provider declares, as `key=value`. Repeatable.
        #[arg(long, value_name = "KEY=VALUE")]
        set: Vec<String>,
        /// Save without asking the provider first: for a machine with no
        /// network, or a key set up for later.
        #[arg(long = "no-verify")]
        no_verify: bool,
    },
    /// Forget a setup: its table in `~/.orrery/config.toml`, and any sign-in
    /// stored for it.
    Remove {
        /// The setup, as `orrery providers` names it.
        #[arg(value_name = "NAME")]
        name: String,
    },
    /// Say whether each setup has a key, and where it comes from, without
    /// dialling anything.
    ///
    /// Exits 0 when every one is ready and 5 when one needs a key, so a
    /// script can ask.
    Status {
        /// One setup, or one provider kind. Every setup when omitted.
        #[arg(value_name = "NAME")]
        name: Option<String>,
    },
}

/// `orrery permissions ...`
#[derive(Debug, Subcommand)]
pub enum PermissionsCommand {
    /// Explain what would happen to a call, naming the rule, layer, file and line.
    Explain {
        // Every example below is run back through the parser by
        // `tests/permissions_enforced.rs`. Help that documents a spelling the
        // parser rejects — as this line did, with
        // `builtin.write:$WORKSPACE/src/**` — is its own defect.
        /// One call in the rule grammar: `read(./src/main.rs)`,
        /// `write(./src/main.rs)`, `spawn(git status)` or `net(domain: docs.rs)`.
        /// A call names one thing; it is not a pattern.
        #[arg(value_name = "CALL")]
        call: String,
        /// Whose permissions to answer for: `agent` (the default), `agent:<name>`
        /// for a sub-agent, `ext:<id>` for an extension.
        ///
        /// A sub-agent's answer is not the agent's: it inherits the agent's
        /// rules and its own file narrows them. The tool list a sub-agent is
        /// offered is filtered through exactly this question.
        #[arg(long, value_name = "SUBJECT")]
        subject: Option<String>,
    },
}

/// `orrery trust ...`
///
/// The verb the trust store never had. A workspace's own `config.toml`, its
/// extensions and its interceptors do not load until somebody has vouched for
/// the workspace, and until this landed the only way to say so was to hand-edit
/// `trust.auto = true` into the user layer — so `orrery init` wrote a file that
/// nothing could activate.
#[derive(Debug, Subcommand)]
pub enum TrustCommand {
    /// Trust a workspace: its own configuration and code load from now on.
    Grant {
        /// Which workspace. Defaults to the one `--workspace` names.
        #[arg(value_name = "PATH")]
        path: Option<std::path::PathBuf>,
    },
    /// Forget the answer for a workspace, so it is untrusted again.
    Revoke {
        /// Which workspace. Defaults to the one `--workspace` names.
        #[arg(value_name = "PATH")]
        path: Option<std::path::PathBuf>,
    },
    /// Let keys go to an endpoint that is not one of their provider's own hosts.
    /// A session asks this once; this is the same answer, for a run that cannot
    /// be asked.
    Endpoint {
        /// The endpoint: a URL, of which its scheme, host and port count.
        #[arg(value_name = "URL")]
        url: String,
    },
    /// Forget the answer for an endpoint, so the next request asks again.
    ForgetEndpoint {
        /// The endpoint: a URL, of which its scheme, host and port count.
        #[arg(value_name = "URL")]
        url: String,
    },
    /// Every stored answer, and what this workspace's is.
    List,
}

/// `orrery config ...`
#[derive(Debug, Subcommand)]
pub enum ConfigCommand {
    /// Explain where a key's value came from, naming the winning layer.
    Explain {
        /// The configuration key.
        #[arg(value_name = "KEY")]
        key: String,
    },
    /// Write one key to `config.toml`, keeping the rest of the file as it is.
    ///
    /// The same key written by hand does the same thing. A value of the wrong
    /// type is refused and nothing is written. A literal secret is refused in
    /// the workspace layer: write `$VAR` there.
    Set {
        /// The dotted key, e.g. `budget.maxTurns` or `providers.groq.model`.
        #[arg(value_name = "KEY")]
        key: String,
        /// The value: TOML (`true`, `42`, `["a"]`) or plain text.
        #[arg(value_name = "VALUE")]
        value: String,
        /// Which file: `user` (`~/.orrery/config.toml`, the default) or
        /// `workspace` (`<workspace>/.orrery/config.toml`).
        #[arg(long, value_enum, default_value = "user")]
        layer: Layer,
    },
    /// Remove one key from `config.toml`.
    Unset {
        /// The dotted key.
        #[arg(value_name = "KEY")]
        key: String,
        /// Which file: `user` (the default) or `workspace`.
        #[arg(long, value_enum, default_value = "user")]
        layer: Layer,
    },
}

/// `orrery eval ...`
#[derive(Debug, Subcommand)]
pub enum EvalCommand {
    /// Run a suite.
    Run {
        /// The suite to run.
        #[arg(value_name = "SUITE")]
        suite: String,
        /// Profiles to run it against.
        #[arg(long, value_name = "NAMES", value_delimiter = ',')]
        profile: Vec<String>,
        /// Models to run it against.
        #[arg(long, value_name = "MODELS", value_delimiter = ',')]
        model: Vec<String>,
        /// Report format.
        #[arg(long, value_name = "FORMAT")]
        format: Option<String>,
    },
    /// Compare two runs.
    Compare {
        /// The baseline run.
        #[arg(value_name = "RUN-A")]
        run_a: String,
        /// The run to compare against it.
        #[arg(value_name = "RUN-B")]
        run_b: String,
    },
    /// Re-open one case of a past run.
    Replay {
        /// The run id.
        #[arg(value_name = "RUN")]
        run: String,
        /// The case id.
        #[arg(long, value_name = "ID")]
        case: String,
    },
}

/// `orrery mcp ...`
///
/// Two questions, and they are deliberately separate: **what is declared** does
/// not start anything, and **what a server offers** does. §4.11's lifecycle —
/// discovered at session start, connected when first needed — would be a
/// sentence in a plan rather than a property if one command did both.
#[derive(Debug, Subcommand)]
pub enum McpCommand {
    /// List declared servers, the layer that declared them, and their health.
    /// Starts no process.
    List,
    /// Connect to one server and list the tools it offers, by the namespaced
    /// `ToolRef` a policy rule would name.
    Tools {
        /// The server name, without the `mcp.` prefix.
        #[arg(value_name = "SERVER")]
        server: String,
    },
    /// Sign in to a server declared with `oauth = true`: opens the
    /// authorization page, catches the answer on a local port, and keeps
    /// the token as runtime state (never in config).
    Login {
        /// The server name, without the `mcp.` prefix.
        #[arg(value_name = "SERVER")]
        server: String,
    },
}

/// `orrery skills ...`
#[derive(Debug, Subcommand)]
pub enum ModelsCommand {
    /// Add a model id to a provider you set up, and save it to your config
    /// (`models = [...]` in `[providers.<provider>]`). `/model` then offers
    /// it; `--use` also makes it the one in use.
    Add {
        /// The provider, as `orrery models` names it: `ollama`.
        #[arg(value_name = "PROVIDER")]
        provider: String,
        /// The model id, as that provider names it: `qwen3:8b`.
        #[arg(value_name = "MODEL")]
        model: String,
        /// Also make it the model in use.
        #[arg(long = "use")]
        use_it: bool,
    },
}

/// `orrery profile ...`
#[derive(Debug, Subcommand)]
pub enum ProfileCommand {
    /// Every profile, `default` first.
    List,
    /// One profile: its model, extensions, skills and env (values masked).
    Show {
        /// The profile's name, as `[profile.<name>]` writes it.
        #[arg(value_name = "NAME")]
        name: String,
    },
}

/// `orrery skills ...`
#[derive(Debug, Subcommand)]
pub enum SkillsCommand {
    /// List discovered skills, with what each one's scripts may do.
    List {
        /// Only the skills this agent may load. A skill scoped elsewhere is
        /// absent, not refused.
        #[arg(long, value_name = "AGENT")]
        agent: Option<String>,
    },
    /// Show one skill's front matter and body.
    Show {
        /// The skill name, from its front matter.
        #[arg(value_name = "NAME")]
        name: String,
    },
    /// Install Orrery's skill, and a short marked block in the instructions
    /// file, for the agent CLIs on this machine (decision 0189). Asks which
    /// unless `--agent` or `--yes` says.
    Install {
        /// Only this agent CLI (repeatable): its launcher id, e.g. `claude`.
        #[arg(long = "agent", value_name = "AGENT")]
        agents: Vec<String>,
        /// Every agent found, without asking.
        #[arg(long)]
        yes: bool,
    },
    /// Write the current text of Orrery's skill where it is installed.
    Update {
        /// Only this agent CLI (repeatable).
        #[arg(long = "agent", value_name = "AGENT")]
        agents: Vec<String>,
    },
    /// Whether Orrery's skill is installed in each agent CLI found. `--json` for a script.
    Status,
    /// Remove exactly what `install` wrote.
    Uninstall {
        /// Only this agent CLI (repeatable).
        #[arg(long = "agent", value_name = "AGENT")]
        agents: Vec<String>,
        /// Every agent, without asking.
        #[arg(long)]
        yes: bool,
    },
}

/// `orrery command ...` (decision 0188): the node, chosen by `--node`, then
/// `ORRERY_NODE_ID`, then `node.default` (decision 0187).
#[derive(Debug, Subcommand)]
pub enum CommandCommand {
    /// Every exposed action, with its description. `--json` for a script.
    List {
        /// The node to ask, by id (`orrery node list`).
        #[arg(long, value_name = "ID")]
        node: Option<String>,
    },
    /// One action in full: its description, input and result.
    Show {
        /// The action's id, as `list` shows it.
        #[arg(value_name = "ID")]
        id: String,
        /// The node to ask, by id.
        #[arg(long, value_name = "ID")]
        node: Option<String>,
    },
    /// Run one action and print its result as JSON.
    Run {
        /// The action's id.
        #[arg(value_name = "ID")]
        id: String,
        /// Its input, a JSON object; `-` reads it from standard input (at most 1 MB).
        #[arg(long, value_name = "JSON")]
        input: Option<String>,
        /// The node to ask, by id.
        #[arg(long, value_name = "ID")]
        node: Option<String>,
        /// The session it acts for; `ORRERY_SESSION` when unset.
        #[arg(long, value_name = "ID")]
        session: Option<String>,
    },
}

/// `orrery workflow ...`
///
/// Two verbs, and the split is the same one `mcp` makes: **asking** whether a
/// file is well-formed must work with no provider in sight, and **running** it
/// is the thing that costs money. Translation #5 — an invalid workflow fails at
/// load, not after three model calls — is a property only if the two are
/// separable.
#[derive(Debug, Subcommand)]
pub enum WorkflowCommand {
    /// Typecheck one and print its steps. Starts no kernel.
    Check {
        /// The `.toml` file.
        #[arg(value_name = "FILE")]
        file: std::path::PathBuf,
    },
    /// Run one to its end and report what it came to.
    Run {
        /// The `.toml` file.
        #[arg(value_name = "FILE")]
        file: std::path::PathBuf,
        /// A token ceiling for the whole run, overriding the workflow's own.
        #[arg(long, value_name = "N")]
        max_tokens: Option<u64>,
    },
}

#[cfg(test)]
mod tests {
    use clap::CommandFactory;

    /// clap's own consistency checks, which otherwise run only when a debug
    /// build parses a command line: a flag naming a missing argument panicked
    /// on every `orrery node …` call before this test existed.
    #[test]
    fn the_command_line_is_well_formed() {
        super::Cli::command().debug_assert();
    }

    #[test]
    fn node_stdio_parses_and_needs_no_subcommand() {
        use clap::Parser;
        let cli = super::Cli::try_parse_from(["orrery", "node", "--stdio"]).unwrap();
        assert!(matches!(
            cli.command,
            Some(super::Command::Node {
                stdio: true,
                machine: None,
                command: None
            })
        ));
        assert!(super::Cli::try_parse_from(["orrery", "node", "--stdio", "up"]).is_err());
    }

    #[test]
    fn node_stdio_takes_a_machine_and_the_machine_needs_stdio() {
        use clap::Parser;
        let cli =
            super::Cli::try_parse_from(["orrery", "node", "--stdio", "--machine", "box"]).unwrap();
        assert!(matches!(
            cli.command,
            Some(super::Command::Node { stdio: true, machine: Some(ref m), command: None }) if m == "box"
        ));
        assert!(super::Cli::try_parse_from(["orrery", "node", "--machine", "box"]).is_err());
    }

    #[test]
    fn node_leave_parses() {
        use clap::Parser;
        let cli = super::Cli::try_parse_from(["orrery", "node", "leave"]).unwrap();
        assert!(matches!(
            cli.command,
            Some(super::Command::Node {
                command: Some(super::NodeCommand::Leave),
                ..
            })
        ));
    }

    /// `--ade` is refused (Orrery Desktop opens the desktop app now); `orrery ade import` still parses.
    #[test]
    fn ade_flag_is_refused_and_ade_import_parses() {
        use clap::Parser;
        assert!(super::Cli::try_parse_from(["orrery", "--ade"]).is_err());
        assert!(super::Cli::try_parse_from(["orrery", "--window"]).is_err());
        let cli =
            super::Cli::try_parse_from(["orrery", "ade", "import", "--check", "--json"]).unwrap();
        assert!(cli.json);
        assert!(matches!(
            cli.command,
            Some(super::Command::Ade {
                command: super::AdeCommand::Import {
                    check: true,
                    skip: false,
                    from: None,
                    source: super::ImportSource::OldAde
                }
            })
        ));
        let cli = super::Cli::try_parse_from([
            "orrery", "ade", "import", "--source", "cmux", "--from", "s.json",
        ])
        .unwrap();
        assert!(matches!(
            cli.command,
            Some(super::Command::Ade {
                command: super::AdeCommand::Import {
                    source: super::ImportSource::Cmux,
                    ..
                }
            })
        ));
        assert!(
            super::Cli::try_parse_from(["orrery", "ade", "import", "--check", "--skip"]).is_err()
        );
    }
}

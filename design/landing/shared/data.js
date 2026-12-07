// design/landing/shared/data.js — the site's demo data, read with ds.use('site-data').
// install: the one-line installers; levels: the home page's level picker; docs: the docs index (pages, sections,
// each page's headings); extensions / extension: the sample list entries; compare: the two comparison tables.
// node design/tools/landing/bake.mjs data <repo root> writes landing/home.data.js and landing/compare.data.js from it.
(self.DS = self.DS || []).push(function (ds) {
  ds.provide('site-data', {
    install: {
      "unix": "curl -fsSL https://getorrery.dev/install.sh | sh",
      "win": "irm https://getorrery.dev/install.ps1 | iex"
    },
    levels: [
      {
        "icon": "cpu",
        "name": "Providers",
        "what": "Any vendor on its own wire, as many named setups as you like.",
        "lines": [
          {
            "cls": "ln k",
            "text": "[providers]"
          },
          {
            "cls": "ln",
            "text": "default = \"ollama\""
          },
          {
            "cls": "ln",
            "text": " "
          },
          {
            "cls": "ln k",
            "text": "[providers.ollama]"
          },
          {
            "cls": "ln",
            "text": "model = \"qwen3:8b\""
          }
        ],
        "cmds": [
          {
            "text": "/providers"
          },
          {
            "text": "/model"
          }
        ],
        "target": false,
        "note": "Same result either way: the command writes this key, and the key alone reproduces it."
      },
      {
        "icon": "terminal",
        "name": "Tools",
        "what": "Which tools exist, and which ones each agent sees.",
        "lines": [
          {
            "cls": "ln k",
            "text": "[agents.reviewer]"
          },
          {
            "cls": "ln",
            "text": "tools = [\"git.*\", \"lsp.*\"]"
          }
        ],
        "cmds": [
          {
            "text": "/mcp"
          }
        ],
        "target": false,
        "note": "Same result either way: the command writes this key, and the key alone reproduces it."
      },
      {
        "icon": "layers",
        "name": "Context · memory",
        "what": "What each agent is told, and the skills it can pull into context.",
        "lines": [
          {
            "cls": "ln k",
            "text": "[agents.reviewer]"
          },
          {
            "cls": "ln",
            "text": "prompt = \"Review the diff. Do not edit.\""
          }
        ],
        "cmds": [
          {
            "text": "/skills"
          }
        ],
        "target": false,
        "note": "Same result either way: the command writes this key, and the key alone reproduces it."
      },
      {
        "icon": "shield",
        "name": "Permissions",
        "what": "Allow, ask or deny, by pattern. A managed layer can only narrow it.",
        "lines": [
          {
            "cls": "ln k",
            "text": "[permissions]"
          },
          {
            "cls": "ln",
            "text": "allow = [\"tool(git.commit)\", \"read(./**)\"]"
          },
          {
            "cls": "ln",
            "text": "ask   = [\"write(./**)\"]"
          }
        ],
        "cmds": [
          {
            "text": "orrery permissions explain"
          }
        ],
        "target": false,
        "note": "Same result either way: the command writes this key, and the key alone reproduces it."
      },
      {
        "icon": "menu",
        "name": "Commands",
        "what": "Slash commands come from your harness and its extensions: declare one and its commands appear.",
        "lines": [
          {
            "cls": "ln k",
            "text": "[extensions.agents]"
          },
          {
            "cls": "ln",
            "text": "dirs = [\"~/team-agents\"]"
          }
        ],
        "cmds": [
          {
            "text": "/help"
          },
          {
            "text": "/agents"
          }
        ],
        "target": false,
        "note": "Same result either way: the command writes this key, and the key alone reproduces it."
      },
      {
        "icon": "columns",
        "name": "UI",
        "what": "The host declares the whole screen; you pick the client that draws it.",
        "lines": [
          {
            "cls": "ln k",
            "text": "[ui]"
          },
          {
            "cls": "ln",
            "text": "default = \"ratatui\""
          }
        ],
        "cmds": [
          {
            "text": "/theme"
          },
          {
            "text": "--ui"
          }
        ],
        "target": false,
        "note": "Same result either way: the command writes this key, and the key alone reproduces it."
      },
      {
        "icon": "bot",
        "name": "Orchestration",
        "what": "Sub-agents, their depth and fan-out, their models and budgets.",
        "lines": [
          {
            "cls": "ln k",
            "text": "[extensions.subagents]"
          },
          {
            "cls": "ln",
            "text": "max_children = 3"
          },
          {
            "cls": "ln",
            "text": "max_depth = 2"
          }
        ],
        "cmds": [
          {
            "text": "/agents"
          },
          {
            "text": "/tasks"
          }
        ],
        "target": false,
        "note": "Same result either way: the command writes this key, and the key alone reproduces it."
      },
      {
        "icon": "refresh",
        "name": "The loop itself",
        "what": "Plan, act, verify, or never call a tool. The flow is yours; the boundary stays.",
        "lines": [
          {
            "cls": "ln k",
            "text": "[harness]"
          },
          {
            "cls": "ln c",
            "text": "# the flow you run — being designed"
          }
        ],
        "cmds": [
          {
            "text": "/harness"
          },
          {
            "text": "--harness"
          }
        ],
        "target": true,
        "note": "The target of decision 0001. Today the kernel's shape is fixed and you set what runs at each phase; selecting a harness is being designed."
      }
    ],
    docs: {
      "pages": [
        {
          "id": "start-install",
          "h": "start_install",
          "t": "Install",
          "s": "Start",
          "k": "install start install orrery installer settings check it build from source install the ade next"
        },
        {
          "id": "start-quickstart",
          "h": "start_quickstart",
          "t": "Quickstart",
          "s": "Start",
          "k": "quickstart start 1. pick a model 2. ask once 3. open the tui try it without any model next"
        },
        {
          "id": "start-first-session",
          "h": "start_first_session",
          "t": "Your first session",
          "s": "Start",
          "k": "your first session start open it trust the workspace talk to it answer a permission prompt leave and come back next"
        },
        {
          "id": "use-sessions",
          "h": "use_sessions",
          "t": "Sessions and resume",
          "s": "Use",
          "k": "sessions and resume use come back to one list and inspect replay what it cost budgets the node keeps sessions running"
        },
        {
          "id": "use-providers",
          "h": "use_providers",
          "t": "Providers and models",
          "s": "Use",
          "k": "providers and models use set one up where a key comes from pick a model how hard it thinks rate limits"
        },
        {
          "id": "use-config",
          "h": "use_config",
          "t": "config.toml and layers",
          "s": "Use",
          "k": "config.toml and layers use the layers ask where a value came from write a key a starter file mistakes fail loudly import from another harness every key"
        },
        {
          "id": "use-profiles",
          "h": "use_profiles",
          "t": "Profiles",
          "s": "Use",
          "k": "profiles use write one use one inspect"
        },
        {
          "id": "use-permissions",
          "h": "use_permissions",
          "t": "Permissions and consent",
          "s": "Use",
          "k": "permissions and consent use rules per-action keys ask why consent consent mode the record"
        },
        {
          "id": "use-tui",
          "h": "use_tui",
          "t": "The TUI and its keys",
          "s": "Use",
          "k": "the tui and its keys use commands keys what you see while it works look down a pipe"
        },
        {
          "id": "ade-agent-mode",
          "h": "ade_agent_mode",
          "t": "Agent mode",
          "s": "ADE",
          "k": "agent mode ade first open the rail start a session work in it keys"
        },
        {
          "id": "ade-ide-mode",
          "h": "ade_ide_mode",
          "t": "IDE mode",
          "s": "ADE",
          "k": "ide mode ade the sidebar files and changes switching modes keys"
        },
        {
          "id": "extend-overview",
          "h": "extend_overview",
          "t": "Extensions",
          "s": "Extend",
          "k": "extensions extend what an extension can provide runtimes tools are namespaced where extensions live see what loaded next"
        },
        {
          "id": "extend-install",
          "h": "extend_install",
          "t": "Install and manage",
          "s": "Extend",
          "k": "install and manage extend install flags grants remove inspect in a session when an organisation pins versions limits"
        },
        {
          "id": "extend-first-extension",
          "h": "extend_first_extension",
          "t": "Write your first extension",
          "s": "Extend",
          "k": "write your first extension extend 1. declare it 2. implement it 3. test it 4. install it what ctx offers other languages next"
        },
        {
          "id": "extend-manifest",
          "h": "extend_manifest",
          "t": "Manifest reference",
          "s": "Extend",
          "k": "manifest reference extend [extension] [provides] [requires] [grants] [process] [listing] errors"
        },
        {
          "id": "extend-mcp",
          "h": "extend_mcp",
          "t": "MCP servers",
          "s": "Extend",
          "k": "mcp servers extend declare one check it limit which servers a profile runs keep secrets out of the file"
        },
        {
          "id": "extend-skills",
          "h": "extend_skills",
          "t": "Skills",
          "s": "Extend",
          "k": "skills extend add one check them scope and scripts in a profile"
        },
        {
          "id": "extend-clients",
          "h": "extend_clients",
          "t": "Clients",
          "s": "Extend",
          "k": "clients extend choosing a client write one what a client must draw prove it with fixtures grants a client over the network"
        },
        {
          "id": "extend-publish",
          "h": "extend_publish",
          "t": "Publish an extension",
          "s": "Extend",
          "k": "publish an extension extend 1. publish the package 2. add your entry how a listed extension installs before you publish limits"
        },
        {
          "id": "automate-run",
          "h": "automate_run",
          "t": "One-shot runs",
          "s": "Automate",
          "k": "one-shot runs automate attach files machine-readable output exit codes a conversation down a pipe in ci"
        },
        {
          "id": "automate-serve-attach",
          "h": "automate_serve_attach",
          "t": "serve and attach",
          "s": "Automate",
          "k": "serve and attach automate orrery serve orrery node: one per machine orrery attach other machines next"
        },
        {
          "id": "automate-wire",
          "h": "automate_wire",
          "t": "The wire protocol",
          "s": "Automate",
          "k": "the wire protocol automate transports requests resuming orrery&#39;s own events declaring what a client draws the schema"
        },
        {
          "id": "automate-sdk",
          "h": "automate_sdk",
          "t": "The SDK",
          "s": "Automate",
          "k": "the sdk automate send files a client never writes state rust extensions are a different sdk"
        },
        {
          "id": "reference-cli",
          "h": "reference_cli",
          "t": "CLI",
          "s": "Reference",
          "k": "cli reference global flags sessions and runs the node orrery cloud providers, models, profiles configuration and trust extensions registry (administrators) records, workflows, evals exit codes"
        },
        {
          "id": "reference-config-keys",
          "h": "reference_config_keys",
          "t": "Config keys",
          "s": "Reference",
          "k": "config keys reference top level [providers] [profile.&lt;name&gt;] and [profiles] [permissions] [budget] [retry] [prices] agents and sub-agents [extensions.&lt;id&gt;] [mcp_servers.&lt;name&gt;] [skills.&lt;name&gt;] [trust] [registry] [ui] [node] and [session] [cloud] and [handoff]"
        },
        {
          "id": "reference-environment",
          "h": "reference_environment",
          "t": "Environment variables",
          "s": "Reference",
          "k": "environment variables reference using orrery provider keys the installer set by orrery for what it starts"
        },
        {
          "id": "work-safely-trust",
          "h": "work_safely_trust",
          "t": "Workspace trust",
          "s": "Work safely",
          "k": "workspace trust work safely decide how the answer is reached what still works untrusted secrets in a workspace file"
        },
        {
          "id": "work-safely-supply-chain",
          "h": "work_safely_supply_chain",
          "t": "Grants and the supply chain",
          "s": "Work safely",
          "k": "grants and the supply chain work safely grants the runtime is the boundary pinned and unpinned what a pin does not cover for an organisation report a problem limits"
        }
      ],
      "sections": [
        "Start",
        "Use",
        "ADE",
        "Extend",
        "Automate",
        "Reference",
        "Work safely"
      ],
      "toc": {
        "start-install": [
          "start-install--install-orrery",
          "start-install--installer-settings",
          "start-install--check-it",
          "start-install--build-from-source",
          "start-install--install-the-ade",
          "start-install--next"
        ],
        "start-quickstart": [
          "start-quickstart--1-pick-a-model",
          "start-quickstart--2-ask-once",
          "start-quickstart--3-open-the-tui",
          "start-quickstart--try-it-without-any-model",
          "start-quickstart--next"
        ],
        "start-first-session": [
          "start-first-session--open-it",
          "start-first-session--trust-the-workspace",
          "start-first-session--talk-to-it",
          "start-first-session--answer-a-permission-prompt",
          "start-first-session--leave-and-come-back",
          "start-first-session--next"
        ],
        "use-sessions": [
          "use-sessions--come-back-to-one",
          "use-sessions--list-and-inspect",
          "use-sessions--replay",
          "use-sessions--what-it-cost",
          "use-sessions--budgets",
          "use-sessions--the-node-keeps-sessions-running"
        ],
        "use-providers": [
          "use-providers--set-one-up",
          "use-providers--where-a-key-comes-from",
          "use-providers--pick-a-model",
          "use-providers--how-hard-it-thinks",
          "use-providers--rate-limits"
        ],
        "use-config": [
          "use-config--the-layers",
          "use-config--ask-where-a-value-came-from",
          "use-config--write-a-key",
          "use-config--a-starter-file",
          "use-config--mistakes-fail-loudly",
          "use-config--import-from-another-harness",
          "use-config--every-key"
        ],
        "use-profiles": [
          "use-profiles--write-one",
          "use-profiles--use-one",
          "use-profiles--inspect"
        ],
        "use-permissions": [
          "use-permissions--rules",
          "use-permissions--per-action-keys",
          "use-permissions--ask-why",
          "use-permissions--consent",
          "use-permissions--consent-mode",
          "use-permissions--the-record"
        ],
        "use-tui": [
          "use-tui--commands",
          "use-tui--keys",
          "use-tui--what-you-see-while-it-works",
          "use-tui--look",
          "use-tui--down-a-pipe"
        ],
        "ade-agent-mode": [
          "ade-agent-mode--first-open",
          "ade-agent-mode--the-rail",
          "ade-agent-mode--start-a-session",
          "ade-agent-mode--work-in-it",
          "ade-agent-mode--keys"
        ],
        "ade-ide-mode": [
          "ade-ide-mode--the-sidebar",
          "ade-ide-mode--files-and-changes",
          "ade-ide-mode--switching-modes",
          "ade-ide-mode--keys"
        ],
        "extend-overview": [
          "extend-overview--what-an-extension-can-provide",
          "extend-overview--runtimes",
          "extend-overview--tools-are-namespaced",
          "extend-overview--where-extensions-live",
          "extend-overview--see-what-loaded",
          "extend-overview--next"
        ],
        "extend-install": [
          "extend-install--install",
          "extend-install--flags",
          "extend-install--grants",
          "extend-install--remove",
          "extend-install--inspect",
          "extend-install--in-a-session",
          "extend-install--when-an-organisation-pins-versions",
          "extend-install--limits"
        ],
        "extend-first-extension": [
          "extend-first-extension--1-declare-it",
          "extend-first-extension--2-implement-it",
          "extend-first-extension--3-test-it",
          "extend-first-extension--4-install-it",
          "extend-first-extension--what-ctx-offers",
          "extend-first-extension--other-languages",
          "extend-first-extension--next"
        ],
        "extend-manifest": [
          "extend-manifest--extension",
          "extend-manifest--provides",
          "extend-manifest--requires",
          "extend-manifest--grants",
          "extend-manifest--process",
          "extend-manifest--listing",
          "extend-manifest--errors"
        ],
        "extend-mcp": [
          "extend-mcp--declare-one",
          "extend-mcp--check-it",
          "extend-mcp--limit-which-servers-a-profile-runs",
          "extend-mcp--keep-secrets-out-of-the-file"
        ],
        "extend-skills": [
          "extend-skills--add-one",
          "extend-skills--check-them",
          "extend-skills--scope-and-scripts",
          "extend-skills--in-a-profile"
        ],
        "extend-clients": [
          "extend-clients--choosing-a-client",
          "extend-clients--write-one",
          "extend-clients--what-a-client-must-draw",
          "extend-clients--prove-it-with-fixtures",
          "extend-clients--grants",
          "extend-clients--a-client-over-the-network"
        ],
        "extend-publish": [
          "extend-publish--1-publish-the-package",
          "extend-publish--2-add-your-entry",
          "extend-publish--how-a-listed-extension-installs",
          "extend-publish--before-you-publish",
          "extend-publish--limits"
        ],
        "automate-run": [
          "automate-run--attach-files",
          "automate-run--machine-readable-output",
          "automate-run--exit-codes",
          "automate-run--a-conversation-down-a-pipe",
          "automate-run--in-ci"
        ],
        "automate-serve-attach": [
          "automate-serve-attach--orrery-serve",
          "automate-serve-attach--orrery-node-one-per-machine",
          "automate-serve-attach--orrery-attach",
          "automate-serve-attach--other-machines",
          "automate-serve-attach--next"
        ],
        "automate-wire": [
          "automate-wire--transports",
          "automate-wire--requests",
          "automate-wire--resuming",
          "automate-wire--orrerys-own-events",
          "automate-wire--declaring-what-a-client-draws",
          "automate-wire--the-schema"
        ],
        "automate-sdk": [
          "automate-sdk--send-files",
          "automate-sdk--a-client-never-writes-state",
          "automate-sdk--rust",
          "automate-sdk--extensions-are-a-different-sdk"
        ],
        "reference-cli": [
          "reference-cli--global-flags",
          "reference-cli--sessions-and-runs",
          "reference-cli--the-node",
          "reference-cli--orrery-cloud",
          "reference-cli--providers-models-profiles",
          "reference-cli--configuration-and-trust",
          "reference-cli--extensions",
          "reference-cli--registry-administrators",
          "reference-cli--records-workflows-evals",
          "reference-cli--exit-codes"
        ],
        "reference-config-keys": [
          "reference-config-keys--top-level",
          "reference-config-keys--providers",
          "reference-config-keys--profile-name-and-profiles",
          "reference-config-keys--permissions",
          "reference-config-keys--budget",
          "reference-config-keys--retry",
          "reference-config-keys--prices",
          "reference-config-keys--agents-and-sub-agents",
          "reference-config-keys--extensions-id",
          "reference-config-keys--mcp-servers-name",
          "reference-config-keys--skills-name",
          "reference-config-keys--trust",
          "reference-config-keys--registry",
          "reference-config-keys--ui",
          "reference-config-keys--node-and-session",
          "reference-config-keys--cloud-and-handoff"
        ],
        "reference-environment": [
          "reference-environment--using-orrery",
          "reference-environment--provider-keys",
          "reference-environment--the-installer",
          "reference-environment--set-by-orrery-for-what-it-starts"
        ],
        "work-safely-trust": [
          "work-safely-trust--decide",
          "work-safely-trust--how-the-answer-is-reached",
          "work-safely-trust--what-still-works-untrusted",
          "work-safely-trust--secrets-in-a-workspace-file"
        ],
        "work-safely-supply-chain": [
          "work-safely-supply-chain--grants",
          "work-safely-supply-chain--the-runtime-is-the-boundary",
          "work-safely-supply-chain--pinned-and-unpinned",
          "work-safely-supply-chain--what-a-pin-does-not-cover",
          "work-safely-supply-chain--for-an-organisation",
          "work-safely-supply-chain--report-a-problem",
          "work-safely-supply-chain--limits"
        ]
      }
    },
    extensions: [
      {
        "id": "buildgraph",
        "n": "buildgraph",
        "kinds": [
          "tools",
          "commands"
        ],
        "d": "Which modules a change touches, from your build graph: buildgraph.impacted and buildgraph.deps.",
        "a": "example",
        "ver": "1.3.0",
        "g": [
          "read",
          "spawn",
          "net"
        ],
        "kw": [
          "orrery-extension",
          "build"
        ],
        "added": "2026-09-02",
        "updated": "2026-10-28",
        "dl": "1,234"
      },
      {
        "id": "jira",
        "n": "@example/orrery-ext-jira",
        "kinds": [
          "tools"
        ],
        "d": "Jira issues as tools through a bundled MCP server.",
        "a": "example",
        "ver": "0.4.2",
        "g": [
          "net",
          "creds",
          "spawn"
        ],
        "kw": [
          "orrery-extension",
          "mcp"
        ],
        "npm": "@example/orrery-ext-jira",
        "added": "2026-08-15",
        "updated": "2026-08-15",
        "dl": "56"
      },
      {
        "id": "changelog",
        "n": "changelog",
        "kinds": [
          "commands"
        ],
        "d": "Writes a changelog entry from the commits since the last tag.",
        "a": "someone-else",
        "ver": "2.0.0",
        "g": [
          "read",
          "write"
        ],
        "kw": [
          "orrery-extension",
          "skill"
        ],
        "added": "2026-10-01"
      },
      {
        "id": "zen-theme",
        "n": "zen-theme",
        "kinds": [
          "ui"
        ],
        "d": "A quiet theme for the terminal UI.",
        "a": "third",
        "ver": "0.1.0",
        "g": [],
        "kw": [
          "orrery-extension",
          "theme"
        ],
        "added": "2026-07-20",
        "updated": "2026-10-30"
      },
      {
        "id": "sqlite-sessions",
        "n": "sqlite-sessions",
        "kinds": [
          "session-store"
        ],
        "d": "The session store on SQLite, the one Orrery ships with.",
        "a": "orrery",
        "ver": "0.24.11",
        "g": [
          "write"
        ],
        "kw": [
          "orrery-extension",
          "session"
        ],
        "added": "2026-06-01",
        "updated": "2026-10-29",
        "builtin": true
      }
    ],
    extension: {
      "found": {
        "id": "buildgraph",
        "n": "buildgraph",
        "kinds": [
          "tools",
          "commands"
        ],
        "d": "Which modules a change touches, from your build graph: buildgraph.impacted and buildgraph.deps.",
        "a": "example",
        "ver": "1.3.0",
        "npm": "@example/orrery-ext-buildgraph",
        "src": "npm:@example/orrery-ext-buildgraph",
        "srcHref": "https://www.npmjs.com/package/@example/orrery-ext-buildgraph",
        "srcLabel": "npm",
        "srcText": "@example/orrery-ext-buildgraph",
        "repo": "https://github.com/example/buildgraph",
        "repoText": "github.com/example/buildgraph",
        "kw": [
          "orrery-extension",
          "build"
        ],
        "caps": [
          [
            "read",
            "$WORKSPACE/**"
          ],
          [
            "spawn",
            "java"
          ],
          [
            "net",
            "api.buildgraph.io"
          ]
        ],
        "sha": "abababababababababababababababababababababababababababababababab",
        "added": "2026-09-02",
        "updated": "2026-10-28",
        "dl": "1,234",
        "released": "2026-10-28",
        "builtin": false
      },
      "builtin": {
        "id": "sqlite-sessions",
        "n": "sqlite-sessions",
        "kinds": [
          "session-store"
        ],
        "d": "The session store on SQLite, the one Orrery ships with.",
        "a": "orrery",
        "ver": "0.24.11",
        "npm": "",
        "src": "github:kouji-dev/orrery-releases",
        "srcHref": "https://github.com/kouji-dev/orrery-releases",
        "srcLabel": "GitHub",
        "srcText": "kouji-dev/orrery-releases",
        "repo": "https://github.com/kouji-dev/orrery-releases",
        "repoText": "github.com/kouji-dev/orrery-releases",
        "kw": [
          "orrery-extension",
          "session"
        ],
        "caps": [
          [
            "write",
            "$ORRERY_HOME/sessions.db"
          ]
        ],
        "sha": "",
        "added": "2026-06-01",
        "updated": "2026-10-29",
        "dl": "",
        "released": "",
        "builtin": true
      }
    },
    compare: {
      "harness": {
        "TOOLS": [
          "Orrery",
          "Pi",
          "Codex",
          "Claude Code",
          "OpenCode"
        ],
        "LOGO": {
          "Orrery": "",
          "Pi": "pi",
          "Codex": "codex",
          "Claude Code": "claude",
          "OpenCode": "opencode"
        },
        "heroA": "Orrery next to",
        "heroB": "Pi, Codex, Claude Code and OpenCode",
        "lead": "Five good agent harnesses. This is where they differ, feature by feature, so you can pick the one that fits how you work.",
        "checked": "Checked against each project's docs, October 2026",
        "GROUPS": [
          {
            "id": "basics",
            "name": "The basics",
            "rows": [
              {
                "f": "Open source",
                "h": "",
                "w": [],
                "c": [
                  {
                    "m": "y",
                    "t": "MIT"
                  },
                  {
                    "m": "y",
                    "t": "MIT"
                  },
                  {
                    "m": "y",
                    "t": "Apache-2.0"
                  },
                  {
                    "m": "n",
                    "t": "Public repo, proprietary licence"
                  },
                  {
                    "m": "y",
                    "t": "MIT"
                  }
                ]
              },
              {
                "f": "Written in",
                "h": "",
                "w": [],
                "c": [
                  {
                    "m": "",
                    "t": "Rust"
                  },
                  {
                    "m": "",
                    "t": "TypeScript"
                  },
                  {
                    "m": "",
                    "t": "Rust"
                  },
                  {
                    "m": "",
                    "t": "TypeScript"
                  },
                  {
                    "m": "",
                    "t": "TypeScript"
                  }
                ]
              },
              {
                "f": "Ships as",
                "h": "",
                "w": [
                  0,
                  2
                ],
                "c": [
                  {
                    "m": "",
                    "t": "One small binary"
                  },
                  {
                    "m": "",
                    "t": "An npm package"
                  },
                  {
                    "m": "",
                    "t": "npm, Homebrew or a binary"
                  },
                  {
                    "m": "",
                    "t": "Native installer, Homebrew, WinGet"
                  },
                  {
                    "m": "",
                    "t": "npm, Homebrew, Scoop and more"
                  }
                ]
              }
            ]
          },
          {
            "id": "models",
            "name": "Models",
            "rows": [
              {
                "f": "Providers",
                "h": "",
                "w": [
                  0,
                  1,
                  4
                ],
                "c": [
                  {
                    "m": "y",
                    "t": "Built in: Anthropic, OpenAI, Gemini, Ollama, vLLM, any OpenAI-compatible. Anything else: write a provider extension"
                  },
                  {
                    "m": "y",
                    "t": "15+ providers, hundreds of models"
                  },
                  {
                    "m": "p",
                    "t": "OpenAI first; others through Chat- or Responses-compatible config"
                  },
                  {
                    "m": "p",
                    "t": "Claude models, through Anthropic, Bedrock, Vertex or Foundry"
                  },
                  {
                    "m": "y",
                    "t": "75+ providers through Models.dev"
                  }
                ]
              },
              {
                "f": "Local models",
                "h": "",
                "w": [],
                "c": [
                  {
                    "m": "y",
                    "t": "Ollama and vLLM"
                  },
                  {
                    "m": "y",
                    "t": "Ollama and others"
                  },
                  {
                    "m": "y",
                    "t": "--oss with Ollama or LM Studio"
                  },
                  {
                    "m": "n",
                    "t": "No"
                  },
                  {
                    "m": "y",
                    "t": "Yes"
                  }
                ]
              }
            ]
          },
          {
            "id": "extend",
            "name": "Extend it",
            "rows": [
              {
                "f": "What you can change",
                "h": "",
                "w": [
                  0
                ],
                "c": [
                  {
                    "m": "y",
                    "t": "Every part: providers, tools, memory, permissions, commands, UI"
                  },
                  {
                    "m": "y",
                    "t": "Extensions, skills, prompt templates, themes"
                  },
                  {
                    "m": "p",
                    "t": "Skills, plugins and MCP servers"
                  },
                  {
                    "m": "p",
                    "t": "Plugins: commands, agents, hooks, skills, MCP"
                  },
                  {
                    "m": "y",
                    "t": "Plugins that hook chat, tools, permissions, sessions"
                  }
                ]
              },
              {
                "f": "Extension languages",
                "h": "",
                "w": [
                  0
                ],
                "c": [
                  {
                    "m": "y",
                    "t": "Rust, TypeScript, or any plain process"
                  },
                  {
                    "m": "p",
                    "t": "TypeScript"
                  },
                  {
                    "m": "p",
                    "t": "Markdown skills; MCP servers in any language"
                  },
                  {
                    "m": "p",
                    "t": "Markdown; hooks as shell commands; MCP in any language"
                  },
                  {
                    "m": "p",
                    "t": "JavaScript or TypeScript"
                  }
                ]
              },
              {
                "f": "MCP",
                "h": "",
                "w": [
                  2
                ],
                "c": [
                  {
                    "m": "y",
                    "t": "Yes, through /mcp"
                  },
                  {
                    "m": "y",
                    "t": "Built in"
                  },
                  {
                    "m": "y",
                    "t": "As a client, and as a server"
                  },
                  {
                    "m": "y",
                    "t": "Yes"
                  },
                  {
                    "m": "y",
                    "t": "Local and remote servers"
                  }
                ]
              }
            ]
          },
          {
            "id": "agents",
            "name": "Agents",
            "rows": [
              {
                "f": "Sub-agents",
                "h": "",
                "w": [],
                "c": [
                  {
                    "m": "y",
                    "t": "Fresh or forked context, with depth and fan-out limits"
                  },
                  {
                    "m": "n",
                    "t": "Not built in; add one with an extension"
                  },
                  {
                    "m": "y",
                    "t": "Delegates to specialised agents"
                  },
                  {
                    "m": "y",
                    "t": "Subagents"
                  },
                  {
                    "m": "y",
                    "t": "Built-in and custom agents"
                  }
                ]
              },
              {
                "f": "Make an agent from inside",
                "h": "",
                "w": [
                  0,
                  3
                ],
                "c": [
                  {
                    "m": "y",
                    "t": "/agents create writes the file for you"
                  },
                  {
                    "m": "p",
                    "t": "Through an extension"
                  },
                  {
                    "m": "p",
                    "t": "Write the agent file by hand"
                  },
                  {
                    "m": "y",
                    "t": "/agents"
                  },
                  {
                    "m": "p",
                    "t": "Write the agent file by hand"
                  }
                ]
              }
            ]
          },
          {
            "id": "safety",
            "name": "Safety",
            "rows": [
              {
                "f": "Permission prompts",
                "h": "",
                "w": [
                  0,
                  3
                ],
                "c": [
                  {
                    "m": "y",
                    "t": "Allow, ask or deny by pattern; a managed layer can only narrow it"
                  },
                  {
                    "m": "n",
                    "t": "None built in; use a container or add one"
                  },
                  {
                    "m": "y",
                    "t": "Approval modes"
                  },
                  {
                    "m": "y",
                    "t": "Permission modes and managed settings"
                  },
                  {
                    "m": "p",
                    "t": "Allow, ask or deny per tool; most allow by default"
                  }
                ]
              },
              {
                "f": "OS-level sandbox",
                "h": "",
                "w": [
                  2,
                  3
                ],
                "c": [
                  {
                    "m": "n",
                    "t": "Not yet"
                  },
                  {
                    "m": "n",
                    "t": "Run it in a container"
                  },
                  {
                    "m": "y",
                    "t": "Seatbelt on macOS, Landlock on Linux"
                  },
                  {
                    "m": "y",
                    "t": "Yes"
                  },
                  {
                    "m": "n",
                    "t": "Not in its docs"
                  }
                ]
              }
            ]
          },
          {
            "id": "run",
            "name": "Run it",
            "rows": [
              {
                "f": "Scripts and CI",
                "h": "",
                "w": [],
                "c": [
                  {
                    "m": "y",
                    "t": "orrery run -p, with --json events"
                  },
                  {
                    "m": "y",
                    "t": "Print and JSON mode"
                  },
                  {
                    "m": "y",
                    "t": "codex exec"
                  },
                  {
                    "m": "y",
                    "t": "claude -p"
                  },
                  {
                    "m": "y",
                    "t": "opencode run"
                  }
                ]
              },
              {
                "f": "Embed it in your app",
                "h": "",
                "w": [],
                "c": [
                  {
                    "m": "p",
                    "t": "TypeScript and Rust SDK; not published yet"
                  },
                  {
                    "m": "y",
                    "t": "SDK, and RPC over stdin"
                  },
                  {
                    "m": "y",
                    "t": "Runs as an MCP server"
                  },
                  {
                    "m": "y",
                    "t": "Agent SDK"
                  },
                  {
                    "m": "y",
                    "t": "HTTP server and SDK"
                  }
                ]
              },
              {
                "f": "Pick a session back up",
                "h": "",
                "w": [],
                "c": [
                  {
                    "m": "y",
                    "t": "orrery --continue or --resume"
                  },
                  {
                    "m": "y",
                    "t": "Tree history you can export or share"
                  },
                  {
                    "m": "y",
                    "t": "codex resume"
                  },
                  {
                    "m": "y",
                    "t": "Resume, checkpoints and rewind"
                  },
                  {
                    "m": "y",
                    "t": "Sessions with share links"
                  }
                ]
              }
            ]
          },
          {
            "id": "where",
            "name": "Where it runs",
            "rows": [
              {
                "f": "Desktop app",
                "h": "",
                "w": [
                  0,
                  2,
                  3
                ],
                "c": [
                  {
                    "m": "y",
                    "t": "Orrery Desktop, free"
                  },
                  {
                    "m": "n",
                    "t": "No"
                  },
                  {
                    "m": "y",
                    "t": "The Codex app"
                  },
                  {
                    "m": "y",
                    "t": "Yes"
                  },
                  {
                    "m": "p",
                    "t": "In beta"
                  }
                ]
              },
              {
                "f": "IDE extension",
                "h": "",
                "w": [
                  2,
                  3,
                  4
                ],
                "c": [
                  {
                    "m": "n",
                    "t": "No; Orrery Desktop is its own app"
                  },
                  {
                    "m": "n",
                    "t": "No"
                  },
                  {
                    "m": "y",
                    "t": "Yes"
                  },
                  {
                    "m": "y",
                    "t": "VS Code and JetBrains"
                  },
                  {
                    "m": "y",
                    "t": "VS Code, Cursor, Zed and more"
                  }
                ]
              },
              {
                "f": "Runs other agents beside it",
                "h": "",
                "w": [
                  0
                ],
                "c": [
                  {
                    "m": "y",
                    "t": "Orrery Desktop runs Claude Code, Codex, Cursor, pi or a shell in each session"
                  },
                  {
                    "m": "n",
                    "t": "Its own agent only"
                  },
                  {
                    "m": "n",
                    "t": "Its own agent only"
                  },
                  {
                    "m": "n",
                    "t": "Its own agent only"
                  },
                  {
                    "m": "n",
                    "t": "Its own agent only"
                  }
                ]
              },
              {
                "f": "Phone and web",
                "h": "",
                "w": [
                  2,
                  3
                ],
                "c": [
                  {
                    "m": "p",
                    "t": "Through Orrery Cloud, coming soon"
                  },
                  {
                    "m": "n",
                    "t": "No"
                  },
                  {
                    "m": "y",
                    "t": "Cloud tasks from ChatGPT"
                  },
                  {
                    "m": "y",
                    "t": "Remote Control and the web"
                  },
                  {
                    "m": "p",
                    "t": "Remote control through its server"
                  }
                ]
              }
            ]
          }
        ]
      },
      "ade": {
        "TOOLS": [
          "Orrery ADE",
          "Conductor",
          "Cursor",
          "Codex app",
          "Claude Code desktop",
          "Orca"
        ],
        "LOGO": {
          "Orrery ADE": "",
          "Conductor": "gl:C",
          "Cursor": "cursor",
          "Codex app": "codex",
          "Claude Code desktop": "claude",
          "Orca": "gl:O"
        },
        "heroA": "The ADE next to",
        "heroB": "Conductor, Cursor, Codex, Claude Code and Orca",
        "lead": "Six apps for running coding agents. This is where they differ, feature by feature, including where the ADE falls short, so you can pick the one that fits how you work.",
        "checked": "Checked against each project's docs, November 2026",
        "GROUPS": [
          {
            "id": "basics",
            "name": "The basics",
            "rows": [
              {
                "f": "Mac, Windows, Linux",
                "h": "",
                "w": [
                  0,
                  2,
                  3,
                  5
                ],
                "c": [
                  {
                    "m": "y",
                    "t": "All three; Macs on Apple silicon"
                  },
                  {
                    "m": "n",
                    "t": "Mac only"
                  },
                  {
                    "m": "y",
                    "t": "All three"
                  },
                  {
                    "m": "y",
                    "t": "All three"
                  },
                  {
                    "m": "p",
                    "t": "All three; Linux in beta"
                  },
                  {
                    "m": "y",
                    "t": "All three"
                  }
                ]
              },
              {
                "f": "Price",
                "h": "",
                "w": [
                  0,
                  5
                ],
                "c": [
                  {
                    "m": "y",
                    "t": "Free; you pay for your agents"
                  },
                  {
                    "m": "y",
                    "t": "Free for now"
                  },
                  {
                    "m": "p",
                    "t": "Free tier, then from $8 a month"
                  },
                  {
                    "m": "y",
                    "t": "Comes with ChatGPT, even Free"
                  },
                  {
                    "m": "p",
                    "t": "Needs a paid Claude plan"
                  },
                  {
                    "m": "y",
                    "t": "Free; you pay for your agents"
                  }
                ]
              },
              {
                "f": "Open source",
                "h": "",
                "w": [
                  5
                ],
                "c": [
                  {
                    "m": "n",
                    "t": "Private source"
                  },
                  {
                    "m": "n",
                    "t": "No public source found"
                  },
                  {
                    "m": "n",
                    "t": "Proprietary"
                  },
                  {
                    "m": "p",
                    "t": "Only the CLI, Apache-2.0"
                  },
                  {
                    "m": "n",
                    "t": "Proprietary"
                  },
                  {
                    "m": "y",
                    "t": "MIT"
                  }
                ]
              },
              {
                "f": "Who is behind it",
                "h": "",
                "w": [],
                "c": [
                  {
                    "m": "",
                    "t": "Independent, in beta"
                  },
                  {
                    "m": "n",
                    "t": "Meta; winding down from 2027"
                  },
                  {
                    "m": "",
                    "t": "Cursor, selling its own plans"
                  },
                  {
                    "m": "",
                    "t": "OpenAI, for its own models"
                  },
                  {
                    "m": "",
                    "t": "Anthropic, for its own models"
                  },
                  {
                    "m": "",
                    "t": "Stably, in the open"
                  }
                ]
              }
            ]
          },
          {
            "id": "agents",
            "name": "Agents and models",
            "rows": [
              {
                "f": "Agents it runs",
                "h": "",
                "w": [
                  0,
                  5
                ],
                "c": [
                  {
                    "m": "y",
                    "t": "Six CLIs, plus its own harness"
                  },
                  {
                    "m": "p",
                    "t": "Four CLIs"
                  },
                  {
                    "m": "n",
                    "t": "Its own agent"
                  },
                  {
                    "m": "n",
                    "t": "Codex only"
                  },
                  {
                    "m": "n",
                    "t": "Claude Code only"
                  },
                  {
                    "m": "y",
                    "t": "Any agent CLI"
                  }
                ]
              },
              {
                "f": "Models",
                "h": "",
                "w": [
                  0
                ],
                "c": [
                  {
                    "m": "y",
                    "t": "Any provider or local, in its harness"
                  },
                  {
                    "m": "p",
                    "t": "Whatever its agents allow"
                  },
                  {
                    "m": "p",
                    "t": "Its list; others at API price"
                  },
                  {
                    "m": "p",
                    "t": "OpenAI, or a Responses endpoint"
                  },
                  {
                    "m": "p",
                    "t": "Claude only, on several clouds"
                  },
                  {
                    "m": "p",
                    "t": "Whatever its agents allow"
                  }
                ]
              }
            ]
          },
          {
            "id": "parallel",
            "name": "Run many",
            "rows": [
              {
                "f": "How you work with them",
                "h": "",
                "w": [],
                "c": [
                  {
                    "m": "y",
                    "t": "Chat or terminals; switch modes"
                  },
                  {
                    "m": "y",
                    "t": "Workspaces and their diffs"
                  },
                  {
                    "m": "y",
                    "t": "Agents Window, or the classic IDE"
                  },
                  {
                    "m": "y",
                    "t": "Chats, grouped by project"
                  },
                  {
                    "m": "y",
                    "t": "One session per task"
                  },
                  {
                    "m": "y",
                    "t": "Terminals with splits"
                  }
                ]
              },
              {
                "f": "Keeping agents apart",
                "h": "",
                "w": [],
                "c": [
                  {
                    "m": "y",
                    "t": "Always a worktree and branch"
                  },
                  {
                    "m": "y",
                    "t": "Always a worktree"
                  },
                  {
                    "m": "y",
                    "t": "Isolated checkouts, or the cloud"
                  },
                  {
                    "m": "y",
                    "t": "Worktree, with handoff to Local"
                  },
                  {
                    "m": "p",
                    "t": "Worktree, off by default"
                  },
                  {
                    "m": "y",
                    "t": "A worktree each"
                  }
                ]
              }
            ]
          },
          {
            "id": "review",
            "name": "Review and ship",
            "rows": [
              {
                "f": "Reviewing changes",
                "h": "",
                "w": [
                  1
                ],
                "c": [
                  {
                    "m": "y",
                    "t": "Line comments reach the live agent"
                  },
                  {
                    "m": "y",
                    "t": "Line comments, and edit in the diff"
                  },
                  {
                    "m": "p",
                    "t": "Diffs view; no line comments in docs"
                  },
                  {
                    "m": "y",
                    "t": "Line comments; stage or revert"
                  },
                  {
                    "m": "y",
                    "t": "Line comments, file by file"
                  },
                  {
                    "m": "y",
                    "t": "Line notes sent to the agent"
                  }
                ]
              },
              {
                "f": "Shipping",
                "h": "",
                "w": [
                  1,
                  4,
                  5
                ],
                "c": [
                  {
                    "m": "p",
                    "t": "Commit and push; no PR button yet"
                  },
                  {
                    "m": "y",
                    "t": "Creates and merges PRs"
                  },
                  {
                    "m": "y",
                    "t": "Manages PRs in the app"
                  },
                  {
                    "m": "p",
                    "t": "Commit and push; PRs not in docs"
                  },
                  {
                    "m": "y",
                    "t": "Auto-fixes and merges PRs; needs gh"
                  },
                  {
                    "m": "y",
                    "t": "Drafts PRs, feeds failed checks back"
                  }
                ]
              }
            ]
          },
          {
            "id": "workbench",
            "name": "The workbench",
            "rows": [
              {
                "f": "Terminal",
                "h": "",
                "w": [
                  5
                ],
                "c": [
                  {
                    "m": "y",
                    "t": "One per agent; the CLI lives there"
                  },
                  {
                    "m": "y",
                    "t": "One per workspace"
                  },
                  {
                    "m": "y",
                    "t": "In the classic editor"
                  },
                  {
                    "m": "y",
                    "t": "One per chat"
                  },
                  {
                    "m": "y",
                    "t": "One pane"
                  },
                  {
                    "m": "y",
                    "t": "GPU-rendered, with splits"
                  }
                ]
              },
              {
                "f": "Code editor",
                "h": "",
                "w": [
                  2
                ],
                "c": [
                  {
                    "m": "y",
                    "t": "Built in, any worktree file"
                  },
                  {
                    "m": "p",
                    "t": "Edits inside diffs"
                  },
                  {
                    "m": "y",
                    "t": "A full IDE"
                  },
                  {
                    "m": "n",
                    "t": "Not for code in its docs"
                  },
                  {
                    "m": "p",
                    "t": "File pane, local sessions only"
                  },
                  {
                    "m": "y",
                    "t": "Built in"
                  }
                ]
              },
              {
                "f": "Language servers",
                "h": "",
                "w": [
                  2
                ],
                "c": [
                  {
                    "m": "y",
                    "t": "Language add-ons, on demand"
                  },
                  {
                    "m": "n",
                    "t": "None in its docs"
                  },
                  {
                    "m": "y",
                    "t": "Any language, via VS Code extensions"
                  },
                  {
                    "m": "n",
                    "t": "None in its docs"
                  },
                  {
                    "m": "p",
                    "t": "Through plugins"
                  },
                  {
                    "m": "y",
                    "t": "Language add-ons"
                  }
                ]
              }
            ]
          },
          {
            "id": "extend",
            "name": "Extend and stay safe",
            "rows": [
              {
                "f": "Extensions",
                "h": "",
                "w": [
                  0,
                  2
                ],
                "c": [
                  {
                    "m": "y",
                    "t": "Written in any language"
                  },
                  {
                    "m": "n",
                    "t": "None in its docs"
                  },
                  {
                    "m": "y",
                    "t": "The VS Code ecosystem"
                  },
                  {
                    "m": "p",
                    "t": "Plugins and skills"
                  },
                  {
                    "m": "p",
                    "t": "Plugins, skills, MCP"
                  },
                  {
                    "m": "y",
                    "t": "Community store, one click"
                  }
                ]
              },
              {
                "f": "Permissions and sandbox",
                "h": "",
                "w": [
                  3,
                  4
                ],
                "c": [
                  {
                    "m": "p",
                    "t": "One policy in its harness; CLIs differ"
                  },
                  {
                    "m": "p",
                    "t": "Left to each agent"
                  },
                  {
                    "m": "p",
                    "t": "CLI sandbox; more on Enterprise"
                  },
                  {
                    "m": "y",
                    "t": "Sandbox modes with approvals"
                  },
                  {
                    "m": "y",
                    "t": "Five modes, sandboxed Bash"
                  },
                  {
                    "m": "n",
                    "t": "None in its docs"
                  }
                ]
              }
            ]
          },
          {
            "id": "reach",
            "name": "Away from the desk",
            "rows": [
              {
                "f": "Other machines",
                "h": "",
                "w": [
                  2,
                  3,
                  4,
                  5
                ],
                "c": [
                  {
                    "m": "n",
                    "t": "Waits for Orrery Cloud"
                  },
                  {
                    "m": "n",
                    "t": "Its Cloud ends 20 November"
                  },
                  {
                    "m": "y",
                    "t": "Cloud agents and SSH"
                  },
                  {
                    "m": "y",
                    "t": "Cloud tasks from ChatGPT"
                  },
                  {
                    "m": "y",
                    "t": "Cloud sessions and SSH"
                  },
                  {
                    "m": "y",
                    "t": "SSH hosts and cloud VMs"
                  }
                ]
              },
              {
                "f": "Phone and web",
                "h": "",
                "w": [
                  2,
                  3,
                  4,
                  5
                ],
                "c": [
                  {
                    "m": "n",
                    "t": "Waits for Orrery Cloud"
                  },
                  {
                    "m": "p",
                    "t": "iOS, until it closes"
                  },
                  {
                    "m": "y",
                    "t": "Phone, web, Slack, Linear"
                  },
                  {
                    "m": "y",
                    "t": "ChatGPT on web and mobile"
                  },
                  {
                    "m": "y",
                    "t": "Web, and Dispatch from your phone"
                  },
                  {
                    "m": "y",
                    "t": "iOS and Android companion"
                  }
                ]
              }
            ]
          }
        ]
      }
    },
  });
});

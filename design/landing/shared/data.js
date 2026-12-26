// design/landing/shared/data.js — the site's demo data, read with ds.use('site-data').
// install: the one-line installers; levels: the home page's level picker; docs: the docs index (pages, sections,
// each page's headings); extensions / extension: the sample list entries.
// node design/tools/landing/bake.mjs data <repo root> writes landing/home.data.js from it.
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
    }
  });
});

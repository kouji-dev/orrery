// design/cloud-landing/shared/data.js — the Cloud site's demo data, read with ds.use('cloudsite-data').
// install: the one-line installers; home.desktop / home.phone: what the home page draws in each variant (the setup
// steps, where "$install" stands for the installer of the system picked; the levels, docs, story, screens and FAQ);
// phoneSteps: the phone story's steps; plans: the waitlist's plans.
(self.DS = self.DS || []).push(function (ds) {
  ds.provide('cloudsite-data', {
    "install": {
      "unix": "curl -fsSL https://getorrery.dev/install.sh | sh",
      "win": "irm https://getorrery.dev/install.ps1 | iex"
    },
    "home": {
      "desktop": {
        "steps": [
          {
            "title": "Install the harness",
            "text": "One script per OS. It checks the release sha256 before it writes anything.",
            "file": "install",
            "foot": "Pin a version with ORRERY_VERSION; join a relay as you install with ORRERY_RELAY.",
            "copy": "$install",
            "mascot": "loading",
            "mood": "installing",
            "lines": [
              [
                "cmd",
                "$install"
              ],
              [
                "out",
                "resolving harness-latest.json …"
              ],
              [
                "out",
                "sha256 verified · installing orrery"
              ],
              [
                "ok",
                "✓ orrery is on your PATH"
              ]
            ]
          },
          {
            "title": "Bring a model",
            "text": "Any provider, as an extension. Set it up in the TUI with /providers, or in one line.",
            "file": "providers",
            "foot": "A key lands in config.toml as \"$GEMINI_API_KEY\": the file holds the variable’s name, never the secret.",
            "copy": "orrery providers add ollama --model qwen3:4b --use",
            "mascot": "thinking",
            "mood": "thinking",
            "lines": [
              [
                "cmd",
                "orrery providers add ollama --model qwen3:4b --use"
              ],
              [
                "ok",
                "✓ ollama set up · qwen3:4b · in use"
              ],
              [
                "cmd",
                "orrery providers add gemini --api-key '$GEMINI_API_KEY'"
              ],
              [
                "ok",
                "✓ gemini set up · 3 models"
              ]
            ]
          },
          {
            "title": "Run a session",
            "text": "Bare orrery opens the TUI. orrery run -p is the same harness for scripts and CI.",
            "file": "session",
            "foot": "Interactive and non-interactive are the same harness: --json streams every event for another tool to read.",
            "copy": "orrery run -p \"add retries to the stripe webhook\"",
            "mascot": "executing",
            "mood": "working",
            "lines": [
              [
                "cmd",
                "orrery run -p \"add retries to the stripe webhook\""
              ],
              [
                "out",
                "● Read src/webhooks/stripe.ts"
              ],
              [
                "out",
                "● Update src/webhooks/retry.ts  +34 −6"
              ],
              [
                "ok",
                "✓ done · 9 tools · 41.2k tok"
              ],
              [
                "note",
                "# or just: orrery — the full TUI"
              ]
            ]
          },
          {
            "title": "Join machines and screens",
            "text": "With Orrery Cloud, each machine dials out to your account. Pair the browser or your phone once.",
            "file": "node",
            "foot": "Approve the code in the web app. From then on the node keeps one outbound connection and proves its key on every connect.",
            "copy": "orrery node join https://app.getorrery.dev",
            "mascot": "done",
            "mood": "in orbit",
            "lines": [
              [
                "cmd",
                "orrery node join https://app.getorrery.dev"
              ],
              [
                "out",
                "enter WXDF-KQ7M in the web app to approve"
              ],
              [
                "ok",
                "✓ approved · this machine is \"laptop\""
              ],
              [
                "cmd",
                "orrery node up --install"
              ],
              [
                "ok",
                "✓ node running · visible on every screen"
              ]
            ]
          }
        ],
        "levels": [
          {
            "name": "Providers",
            "title": "Any model, on its native wire",
            "text": "One extension per vendor, each with its own setup steps. Name instances, give each a kind, switch per session.",
            "code": "[providers.local]\nkind = \"openai-compat\"\nbaseUrl = \"http://localhost:11434/v1\"\nmodel = \"qwen3:4b\""
          },
          {
            "name": "Tools",
            "title": "Which tools exist, and who sees them",
            "text": "Alias tools, hide them per agent, ship your own from any language the extension host speaks.",
            "code": "[tools]\nvisible = [\"read\", \"edit\", \"shell\"]\n[tools.alias]\nsh = \"builtin.shell\""
          },
          {
            "name": "Context",
            "title": "What the model sees",
            "text": "Interceptors at context.build decide what goes in, and context assembly can be a stage of your own flow.",
            "code": "[context]\ninterceptors = [\"repo-map\", \"open-files\"]\nbudget = 120000"
          },
          {
            "name": "Memory",
            "title": "Swap the whole memory provider",
            "text": "File-backed by default. Replace it, and choose how a long session compacts.",
            "code": "[memory]\nprovider = \"memory-file\"\ncompaction = \"summarize\""
          },
          {
            "name": "Permissions",
            "title": "The boundary every harness sits behind",
            "text": "Grants, consent mode and scope, under a managed clamp. Customizable is not the same as unsafe.",
            "code": "[permissions]\nconsent = \"ask\"\nallow = [\"read:*\", \"shell:pnpm test\"]"
          },
          {
            "name": "Commands",
            "title": "Your own slash commands",
            "text": "Contributed by a harness or an extension, available in every client the same way.",
            "code": "[[commands]]\nname = \"ship\"\nrun = \"release-train\""
          },
          {
            "name": "UI",
            "title": "Declare the whole UI",
            "text": "The harness declares one node tree; every client draws it, cell for cell. A client is an extension too.",
            "code": "[ui]\ndefault = \"ratatui\"\n# or \"ink\", or your own client"
          },
          {
            "name": "Orchestration",
            "title": "Sub-agents, steps, joins",
            "text": "An extension on core’s run and agent APIs. Core keeps the tree, its limits and its log.",
            "code": "[orchestration]\nextension = \"subagents\"\nmaxDepth = 3"
          },
          {
            "name": "The loop itself",
            "title": "Plan, act, verify, or something else entirely",
            "text": "The loop driver is an extension. One harness may plan, then act, then verify; another may never call a tool. Both are Orrery harnesses.",
            "code": "[harness]\nflow = \"plan-act-verify\"\n# a flow is something you install"
          }
        ],
        "docs": [
          {
            "kind": "Start",
            "title": "Getting started",
            "text": "Install, pick a provider, run your first session in the TUI and from a script.",
            "path": "running-locally"
          },
          {
            "kind": "Concepts",
            "title": "Vision & invariants",
            "text": "What a harness creator is, every level you can change, and what never moves.",
            "path": "vision"
          },
          {
            "kind": "Reference",
            "title": "Configuration",
            "text": "Every key in config.toml, the layers they live in, and how secrets are written.",
            "path": "config"
          },
          {
            "kind": "Build",
            "title": "Extensions",
            "text": "Tools, commands, providers, clients and elements, in Rust, Node, Wasm or Go.",
            "path": "extensions"
          },
          {
            "kind": "Build",
            "title": "Clients & the UI contract",
            "text": "Declare the UI once; write a client that draws every Tier 1 element.",
            "path": "clients"
          },
          {
            "kind": "Platform",
            "title": "Node, relay & Cloud",
            "text": "How machines join, how clients attach, and what the relay carries.",
            "path": "architecture"
          },
          {
            "kind": "Operate",
            "title": "Self-hosting",
            "text": "Teams plan: run the relay and Orrery Cloud on your own host with Docker Compose.",
            "path": "self-host"
          },
          {
            "kind": "Trust",
            "title": "Security model",
            "text": "Nodes dial out, sealed provider keys, containers per session, the open threat model.",
            "path": "security"
          }
        ],
        "webSeq": [
          {
            "start": "machines",
            "path": "/machines",
            "now": "Your machines in one list: laptop, server and the cloud instance."
          },
          {
            "start": "session",
            "path": "/sessions/stripe-retry",
            "now": "The session on the cloud instance needs you."
          },
          {
            "start": "pushconsent",
            "path": "/sessions/stripe-retry",
            "now": "Tests pass. It asks to push and open a pull request."
          },
          {
            "start": "answered",
            "path": "/sessions/stripe-retry",
            "now": "Answered. Every screen settles at once."
          }
        ],
        "phoneSeq": [
          {
            "start": "push",
            "now": "A push reaches your phone. No content in it."
          },
          {
            "start": "consent",
            "now": "Open it: the exact command, and your answer."
          },
          {
            "start": "answered",
            "now": "Allowed here. The desktop and the browser settle."
          },
          {
            "start": "chat",
            "now": "Back to the chat, on the same session."
          }
        ],
        "deskNow": [
          "Agent mode: every harness session on every machine, as a chat.",
          "Plan, live changes and context beside the conversation.",
          "A consent prompt arrives in the stream, asked on every screen.",
          "Switch to IDE mode for blame, commits and inline review."
        ],
        "screens": [
          {
            "title": "Desktop",
            "text": "The Orrery ADE in Agent mode, playing live.",
            "icon": "M3 5h18v11H3zM8 20h8M12 16v4"
          },
          {
            "title": "Browser",
            "text": "Orrery Cloud: your machines and the same session.",
            "icon": "M3 5h18v14H3zM3 9h18"
          },
          {
            "title": "Phone",
            "text": "A push, the exact command, one tap.",
            "icon": "M7 2.5h10v19H7zM11 18.5h2"
          }
        ],
        "deskCalls": [
          {
            "x": 28,
            "y": 132,
            "t": "Every session, on every machine"
          },
          {
            "x": 470,
            "y": 96,
            "t": "Plan and live changes, beside the chat"
          },
          {
            "x": 250,
            "y": 360,
            "t": "Asked here, and on every screen"
          },
          {
            "x": 430,
            "y": 52,
            "t": "IDE mode: blame, commits, review"
          }
        ],
        "webCalls": [
          {
            "x": 30,
            "y": 150,
            "t": "Laptop, server and cloud: one list"
          },
          {
            "x": 300,
            "y": 130,
            "t": "The same session as on the desktop"
          },
          {
            "x": 300,
            "y": 420,
            "t": "Asked here too"
          },
          {
            "x": 300,
            "y": 420,
            "t": "Settled on every screen"
          }
        ],
        "faqs": [
          {
            "q": "When does Orrery Cloud open?",
            "a": "Soon. The harness and the desktop app are in beta, and free, today. Join the waitlist to hear the day your plan opens, or book a demo to see Cloud running first."
          },
          {
            "q": "Where does my code go?",
            "a": "It stays on the machine that runs the session. The relay carries the live stream between your machines and your screens and stores none of it: prompts, model output, file contents and diffs are not stored on our servers."
          },
          {
            "q": "Which models can I use?",
            "a": "Claude, OpenAI, Gemini and Grok, plus anything with an OpenAI-compatible endpoint: Ollama, vLLM, OpenRouter, Groq, LM Studio and more. You bring the keys and pay the vendor directly."
          },
          {
            "q": "What is free, and what needs a plan?",
            "a": "The harness, the TUI and the desktop app are free on your own machine. Reaching your sessions from the browser or your phone, answering from every screen and a machine that stays on come with an Orrery Cloud plan."
          },
          {
            "q": "Can I self-host Orrery?",
            "a": "Self-hosting the relay and Orrery Cloud comes with the Teams plan, which opens soon. Join the Teams list in Pricing to hear first."
          },
          {
            "q": "What happens when my laptop sleeps?",
            "a": "A session runs on the machine where it started, so it waits until that machine wakes. Start long work on a server or a cloud instance and it keeps going while you are away."
          },
          {
            "q": "Who answers when several screens ask?",
            "a": "Whoever answers first. The question shows on every attached screen, the first answer settles it, and every other screen updates at once."
          },
          {
            "q": "How does billing work?",
            "a": "Monthly, in euros, prorated to the day. Destroying an instance stops billing; powering it off does not, because the server is still reserved for you."
          },
          {
            "q": "Which systems does it run on?",
            "a": "The harness runs on Linux and Windows today, with macOS on Apple silicon in early access. The web app runs in any modern browser and installs on your phone."
          }
        ]
      },
      "phone": {
        "steps": [
          {
            "title": "Install the harness",
            "text": "One script per OS. It checks the release sha256 before it writes anything.",
            "copy": "$install",
            "m": [
              "mark-sm-waiting",
              16,
              "2s"
            ],
            "lines": [
              [
                "cmd",
                "$install"
              ],
              [
                "out",
                "sha256 verified · installing"
              ],
              [
                "ok",
                "✓ orrery is on your PATH"
              ]
            ]
          },
          {
            "title": "Bring a model",
            "text": "Any provider, as an extension. In the TUI with /providers, or in one line.",
            "copy": "orrery providers add ollama --model qwen3:4b --use",
            "m": [
              "mark-sm-thinking",
              30,
              "2.5s"
            ],
            "lines": [
              [
                "cmd",
                "orrery providers add ollama --model qwen3:4b --use"
              ],
              [
                "ok",
                "✓ ollama set up · in use"
              ]
            ]
          },
          {
            "title": "Run a session",
            "text": "Bare orrery opens the TUI. orrery run -p is the same harness for scripts and CI.",
            "copy": "orrery run -p \"add retries to the stripe webhook\"",
            "m": [
              "mark-sm-executing",
              12,
              "1s"
            ],
            "lines": [
              [
                "cmd",
                "orrery run -p \"add retries to the stripe webhook\""
              ],
              [
                "out",
                "● Update retry.ts  +34 −6"
              ],
              [
                "ok",
                "✓ done · 9 tools · 41.2k tok"
              ]
            ]
          },
          {
            "title": "Join machines and screens",
            "text": "With Orrery Cloud, each machine dials out to your account. Pair the browser or this phone once.",
            "copy": "orrery node join https://app.getorrery.dev",
            "m": [
              "mark-sm-done",
              30,
              "2.5s"
            ],
            "lines": [
              [
                "cmd",
                "orrery node join https://app.getorrery.dev"
              ],
              [
                "out",
                "enter WXDF-KQ7M to approve"
              ],
              [
                "ok",
                "✓ approved · \"laptop\""
              ],
              [
                "cmd",
                "orrery node up --install"
              ]
            ]
          }
        ],
        "levels": [
          {
            "name": "Providers",
            "title": "Any model, on its native wire",
            "text": "One extension per vendor, each with its own setup steps.",
            "code": "[providers.local]\nkind = \"openai-compat\"\nmodel = \"qwen3:4b\""
          },
          {
            "name": "Tools",
            "title": "Which tools exist, and who sees them",
            "text": "Alias tools, hide them per agent, ship your own.",
            "code": "[tools]\nvisible = [\"read\", \"edit\", \"shell\"]"
          },
          {
            "name": "Context",
            "title": "What the model sees",
            "text": "Interceptors at context.build decide what goes in.",
            "code": "[context]\ninterceptors = [\"repo-map\"]"
          },
          {
            "name": "Memory",
            "title": "Swap the memory provider",
            "text": "File-backed by default; replace it and choose how a session compacts.",
            "code": "[memory]\nprovider = \"memory-file\""
          },
          {
            "name": "Permissions",
            "title": "The boundary every harness sits behind",
            "text": "Grants, consent mode and scope, under a managed clamp.",
            "code": "[permissions]\nconsent = \"ask\""
          },
          {
            "name": "Commands",
            "title": "Your own slash commands",
            "text": "Contributed by a harness or an extension, in every client.",
            "code": "[[commands]]\nname = \"ship\""
          },
          {
            "name": "UI",
            "title": "Declare the whole UI",
            "text": "One node tree; every client draws it, cell for cell.",
            "code": "[ui]\ndefault = \"ratatui\""
          },
          {
            "name": "Orchestration",
            "title": "Sub-agents, steps, joins",
            "text": "An extension on core’s run and agent APIs.",
            "code": "[orchestration]\nextension = \"subagents\""
          },
          {
            "name": "The loop itself",
            "title": "Plan, act, verify, or anything else",
            "text": "The loop driver is an extension. One harness may plan, act and verify; another may never call a tool.",
            "code": "[harness]\nflow = \"plan-act-verify\""
          }
        ],
        "docs": [
          {
            "kind": "Start",
            "title": "Getting started",
            "text": "Install, pick a provider, run your first session.",
            "path": "running-locally"
          },
          {
            "kind": "Concepts",
            "title": "Vision & invariants",
            "text": "Every level you can change, and what never moves.",
            "path": "vision"
          },
          {
            "kind": "Reference",
            "title": "Configuration",
            "text": "Every key in config.toml and how secrets are written.",
            "path": "config"
          },
          {
            "kind": "Build",
            "title": "Extensions",
            "text": "Tools, commands, providers and clients, in any language.",
            "path": "extensions"
          },
          {
            "kind": "Build",
            "title": "Clients & the UI contract",
            "text": "Write a client that draws every Tier 1 element.",
            "path": "clients"
          },
          {
            "kind": "Platform",
            "title": "Node, relay & Cloud",
            "text": "How machines join and what the relay carries.",
            "path": "architecture"
          },
          {
            "kind": "Operate",
            "title": "Self-hosting",
            "text": "Teams plan: the relay and Orrery Cloud on your own host.",
            "path": "self-host"
          },
          {
            "kind": "Trust",
            "title": "Security model",
            "text": "Nodes dial out, sealed keys, a container per session.",
            "path": "security"
          }
        ],
        "nowP": [
          "A push reaches your phone. No content in it.",
          "Open it: the exact command, and your answer.",
          "Allowed here. The desktop and the browser settle.",
          "Back to the chat, on the same session."
        ],
        "nowW": [
          "Your machines in one list: laptop, server, cloud instance.",
          "The session on the cloud instance needs you.",
          "Tests pass. It asks to push and open a pull request.",
          "Answered. Every screen settles at once."
        ],
        "screens": [
          {
            "title": "Phone",
            "icon": "M7 2.5h10v19H7zM11 18.5h2"
          },
          {
            "title": "Desktop",
            "icon": "M3 5h18v11H3zM8 20h8M12 16v4"
          },
          {
            "title": "Browser",
            "icon": "M3 5h18v14H3zM3 9h18"
          }
        ],
        "faqs": [
          {
            "q": "When does Orrery Cloud open?",
            "a": "Soon. The harness and the desktop app are in beta, and free, today. Join the waitlist to hear the day your plan opens, or book a demo to see Cloud running first."
          },
          {
            "q": "Where does my code go?",
            "a": "It stays on the machine that runs the session. The relay carries the live stream to your screens and stores none of it: prompts, model output, file contents and diffs are not stored on our servers."
          },
          {
            "q": "Which models can I use?",
            "a": "Claude, OpenAI, Gemini and Grok, plus anything with an OpenAI-compatible endpoint: Ollama, vLLM, OpenRouter, Groq, LM Studio and more. You bring the keys."
          },
          {
            "q": "What is free, and what needs a plan?",
            "a": "The harness, the TUI and the desktop app are free on your own machine. Reaching your sessions from the browser or your phone, answering from every screen and a machine that stays on come with an Orrery Cloud plan."
          },
          {
            "q": "Can I self-host Orrery?",
            "a": "Self-hosting the relay and Orrery Cloud comes with the Teams plan, which opens soon. Join the Teams list in Pricing to hear first."
          },
          {
            "q": "What happens when my laptop sleeps?",
            "a": "A session waits until the machine it runs on wakes. Start long work on a server or a cloud instance and it keeps going."
          },
          {
            "q": "Who answers when several screens ask?",
            "a": "Whoever answers first. Every attached screen shows the question, the first answer settles it, and the others update at once."
          },
          {
            "q": "How does billing work?",
            "a": "Monthly, in euros, prorated to the day. Destroying an instance stops billing; powering it off does not."
          },
          {
            "q": "Which systems does it run on?",
            "a": "Linux and Windows today, macOS on Apple silicon in early access. The web app installs on your phone."
          }
        ]
      }
    },
    "phoneSteps": [
      "A push arrives",
      "Read the exact command",
      "Answer · every screen settles",
      "Back to the chat"
    ],
    "plans": [
      "Small",
      "Medium",
      "Large",
      "Teams"
    ]
  });
});

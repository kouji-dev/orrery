---
title: Quickstart
section: Start
order: 2
---

# Quickstart

This page gets you from a fresh install to a first answer. It assumes `orrery` is on your `PATH` ([Install](install.md)).

## 1. Pick a model

Orrery needs a model provider. Two common choices:

**A local model, no key.** Install [Ollama](https://ollama.com) and pull a model:

```bash
ollama pull qwen3:4b
orrery providers add ollama --model qwen3:4b --use
```

**A hosted model.** Keep the key in an environment variable and save only its name:

```bash
export GEMINI_API_KEY=...
orrery providers add gemini --api-key '$GEMINI_API_KEY' --model gemini-2.5-flash --use
```

A fresh install has only `openai-compat`. When the provider you name is one of Orrery's own and not installed yet, `providers add` installs it first and says so in one line; that needs the network once. At a terminal it asks before installing; in a script it installs without asking.

`providers add` then asks the provider for its models before it saves anything. A refused key saves nothing.

What it saves is a few keys in `~/.orrery/config.toml`. Writing them by hand does the same thing, once the provider is installed (`orrery install ollama`):

```toml
[providers]
default = "ollama"

[providers.ollama]
model = "qwen3:4b"
```

## 2. Ask once

![Ask once, print the answer, then exit](../media/run-once.mp4)

```bash
orrery run -p "Summarise README.md in three lines"
```

`run -p` takes one turn, prints the final text and exits. The session id and a resume command go to stderr, so stdout stays the answer.

## 3. Open the TUI

```bash
orrery
```

![Open the TUI and ask a question](../media/tui-first-question.mp4)

Bare `orrery` opens the conversation in your terminal. If nothing is set up yet, it opens `/providers` first and walks you through it. See [Your first session](first-session.md).

## Try it without any model

![Try a fixture recording, no model needed](../media/fixture-no-model.mp4)

The fixture provider replays a recorded model stream from a `.jsonl` file. It needs no key and no network:

```json
{"t":"started","id":"m1"}
{"t":"text-delta","text":"Hello from a fixture."}
{"t":"done","stop":"end-turn"}
```

```bash
orrery --provider fixture:./hello.jsonl run -p "hi"
```

## Next

- [Your first session](first-session.md)
- [Providers and models](../use/providers.md)

# Providers and models

Configuration is the setup (decision 0003): every flow below must leave only
keys in `~/.orrery/config.toml`, and writing those keys by hand must do the
same. Back the file up before this checklist; restore it after.

## A · Listing

- [ ] `& $orrery providers` → every kind and setup, `KEY` column never shows
  a key (`from GEMINI_API_KEY`, `$VAR`, `none needed`, `missing`).
- [ ] `providers status` → exit `5` while a setup in use has no key.
- [ ] `models` → one list across providers; an unreachable one says
  `could not ask: not reachable`.

## B · Gemini

- [ ] `/providers gemini` → page: use it, change key, models, advanced,
  remove.
- [ ] Change key → `$GEMINI_API_KEY` typed as the key keeps only the name in
  the file; a bad key is refused with the reason and nothing is saved.
- [ ] `/model` → Gemini's models listed; pick another → the **same**
  conversation continues on it.
- [ ] `+ add a model…` → type an id → saved to `models`, used.
- [ ] Non-interactive twin:
  `providers add gemini --api-key '$GEMINI_API_KEY' --model <m> --use` →
  same keys in the file (diff it with what the flow wrote).

## C · Ollama / local

- [ ] `--provider ollama:qwen3:4b run -p "hi"` → answers; not saved.
- [ ] Ollama stopped → `connection refused` names the endpoint.
- [ ] `providers add openai-compat --name local --base-url http://localhost:11434/v1 --model qwen3:4b`
  → a second named setup; `/model` offers it.

## C2 · Cost (decision 0019)

- [ ] Gemini turn → footer `$0.00xx`, not `$ —`; `orrery telemetry -n 3` →
  `cost=$…` on each model line.
- [ ] Ollama turn → `$0.00` (local is free).
- [ ] An `openai-compat` setup → `$ —`; `run -p` stderr says
  `cost —: no price for `<model>`: set [prices."<model>"] …`.
- [ ] Add `[prices."<model>"] inputPerMillion / outputPerMillion` → the next
  turn is priced; the same key overrides a Gemini price too.
- [ ] Prices are the providers' pages as of the date in each crate's
  `src/prices.rs`: spot-check one against the live page when testing.

## D · Removing

- [ ] `providers remove local` → the table is gone, other setups intact.
- [ ] `config explain providers.gemini.model` → the layer, file and line.

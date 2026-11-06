# `node-review-mode`

Plan 49's proof for `@getorrery/ext`: a context builder that answers the top of the
prompt, and a compactor that answers it at a checkpoint.

| Hook | Call | Does |
|---|---|---|
| `contextBuilder.top` | `context/top` | Adds a section to what Orrery's default would send |
| `compactor.compact` | `compactor/compact` | Writes the summary and the top that follows it |

Name them in `config.toml`, since installing an extension replaces nothing:

```toml
context = "review-mode"
compactor = "review-summary"
```

Proven end to end by `harness/core/crates/orrery-cli/tests/context.rs`.

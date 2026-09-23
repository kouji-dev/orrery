# orrery-openai-wire

The OpenAI chat-completions wire: request builder, SSE parser, event mapper,
transport and the optional-key auth that four Orrery provider extensions share.

**This is not an extension.** There is no `orrery.toml` here, deliberately. It
contributes nothing, requires nothing and is never loaded — it is a library the
four extensions link:

| Extension | Endpoint | Asks for |
|---|---|---|
| `orrery-ext-provider-ollama` | `http://localhost:11434` (its own `/api/chat`; transport and auth only) | `net = ["http://localhost:11434/**"]`, no creds |
| `orrery-ext-provider-vllm` | `http://localhost:8000/v1` | `net = ["http://localhost:8000/**"]`, no creds |
| `orrery-ext-provider-gemini` | Gemini's native `streamGenerateContent` (transport, SSE splitter and auth only) | `net = ["https://generativelanguage.googleapis.com/**"]`, `creds = ["gemini"]` |
| `orrery-ext-provider-openai-compat` | whatever you configure | `net` for a configured endpoint, `creds` optional |

## Why the split, and why this crate exists

The four used to be one extension, and a manifest is granted whole. That one
declared `net = ["http://localhost/**", "https://**"]` and
`creds = ["openai-compat", "gemini"]`, because one of its four endpoints needed
each. Somebody running only ollama on their laptop was granting blanket
outbound HTTPS and a Gemini credential they never use, which is precisely what
`[requires]` exists to stop.

Splitting the manifests does not mean splitting the bytes: the four are the
same nine keys on the wire and differ in where the server is, which grant holds
the key, and whether a missing key is a locked door or a local model that never
wanted one. That is what lives in each extension. Everything else lives here.

## Tests

```
cargo test -p orrery-openai-wire
```

Every case replays a committed `.sse` file under `tests/fixtures/` through
`RecordedTransport`, in seven-byte slices so a frame split across a chunk
boundary is the default rather than a case somebody remembered to write. **No
socket is opened.** That is why the HTTP side is the `ChatTransport` trait: no
machine running this suite has ollama on it.

Turn the `http` feature off and the crate is the parser, the mapper and
`RecordedTransport` — which is all a fixture replay needs, and no TLS stack.

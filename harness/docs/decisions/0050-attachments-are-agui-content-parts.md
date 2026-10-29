# 0050 · Attachments are AG-UI content parts; the kernel resolves them

**Status.** accepted
**Date.** 2026-10-14
**Amends.** `plans/08-protocol-transport.md` open question 4 (`RunAgentInput` now maps a content-part array, not only a string); `plans/01` (`UserInput` gains `parts`)

## Context

`UserInput.attachments: Vec<ContentBlock>` existed and the kernel already put
it into the turn's message, but nothing filled it: `@orrery/client`'s
`submit(text)` and every control path carried text only, and `/run` read a
user message's `content` as a string. `ContentBlock` is what a model is
sent — provider-neutral but resolved — so a client filling it directly would
decide how a file is shown to the model (inline text, an image part) without
knowing the model, and would put bytes the kernel never checked into the
transcript. AG-UI 1.0 has multimodal user messages: `content` may be an array
of `ContentPart`s (`text`, `image`, `audio`, `video`, `document`), each
media part with a `source` of `data` (base64 + `mimeType`), `url` or `file`.

## Decision

1. **On the wire, attachments are AG-UI `ContentPart`s.** `UserInput.parts`
   is a list of them, AG-UI 1.0's shape verbatim (`orrery_proto::ContentPart`,
   `PartSource`); a file's name rides in `metadata.filename`. `/run` maps a
   user message whose `content` is an array onto `text` + `parts`.
2. **The kernel resolves them before the turn runs**
   (`orrery_kernel::attach::resolve`): a text part, or a `document` whose
   bytes are UTF-8 text, goes inline as text headed by its file name; an
   `image` goes as an image block when the provider declares `images`;
   anything else is refused by name. The resolved blocks are what the turn
   records (`attachments`), never the parts.
3. **Only inline data.** A `url` or `file` source is refused, not fetched: the
   kernel exercises no network or filesystem capability on a client's behalf.
4. **Limits:** 5 MB per file and 10 MB per message, decoded; under the 16 MiB
   frame cap. Clients check first and say so in place; the kernel checks again.
5. **A refused attachment is a run that says why** (`input.attachment`), as a
   busy flow is: never a hang, never a dropped file.
6. `orrery run --attach <path>` (repeatable) builds the same parts from files.

## Consequences

- `@orrery/client` `submit(text, parts)`; `@orrery/chat`'s composer gains the
  attach button, removable chips, and the size message; ADE Agent mode and
  Cloud web/phone get it through the shared component.
- The TUI has no file composer yet; its cells element (`attach`) is ready for
  one.

## Open questions

- Audio, video and non-text documents (PDF) for providers that read them.
- Provider file handles (`file` sources) once a provider uploads files.
- A TUI attach gesture (paste a path, `/attach`).

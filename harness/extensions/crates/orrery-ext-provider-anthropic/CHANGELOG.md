# Changelog

## Unreleased

- Removed the device-code flow and its placeholder client id.
- Three ways in: API key (`x-api-key`), auth token (`ANTHROPIC_AUTH_TOKEN` as Bearer),
  OAuth authorization code + PKCE on `orrery-oauth` with the person's own `oauthClientId`
  (Bearer plus `oauth-2025-04-20`).
- Settings `thinking`, `effort`, `cacheTtl`, `oauthClientId`, `auth`; betas
  `interleaved-thinking-2025-05-14` and `fine-grained-tool-streaming-2025-05-14` with tools
  and thinking; signed thinking replayed; tool ids sanitised.
- The def declares `Endpoint::Fixed`, key help and its settings (decision 0003).

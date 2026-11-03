# Changelog

## Unreleased

- Gateways (decision 0109): `headers` and `query` on every request, messages and model list;
  `"$VAR"` read at start. `compat` says what an endpoint accepts (`cache_control`,
  `cache_control.ttl`, `thinking.type`, `output_config.effort`, `anthropic-beta`); `options` takes
  Anthropic's names (`output_config.effort`, `thinking.display`, `cache_control.ttl`,
  `service_tier`, `inference_geo`, `speed`). `effort` and `cacheTtl` still work.
- Tools stream input with `eager_input_streaming`; the fine-grained beta is no longer sent.
- Fast mode (`options.speed = "fast"`) adds its beta.
- Removed the device-code flow and its placeholder client id.
- Three ways in: API key (`x-api-key`), auth token (`ANTHROPIC_AUTH_TOKEN` as Bearer),
  OAuth authorization code + PKCE on `orrery-oauth` with the person's own `oauthClientId`
  (Bearer plus `oauth-2025-04-20`).
- Settings `thinking`, `effort`, `cacheTtl`, `oauthClientId`, `auth`; betas
  `interleaved-thinking-2025-05-14` and `fine-grained-tool-streaming-2025-05-14` with tools
  and thinking; signed thinking replayed; tool ids sanitised.
- The def declares `Endpoint::Fixed`, key help and its settings (decision 0003).

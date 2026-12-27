# Dual-protocol Ollama transport

The app talks to models over HTTP. OpenAI-compatible `/v1/chat/completions` works for Ollama and for remote servers, but Ollama's native `/api/chat` is the only request path that accepts `num_ctx` and `think: false`. Those two options matter on laptops: a small context window keeps the KV cache from eating RAM, and disabling thinking stops models such as Qwen 3.5 from spending the rewrite budget on hidden reasoning.

When the Ollama provider is selected, the app tries `/api/chat` first and falls back to `/v1/chat/completions` if that path is missing (HTTP 405, or HTTP 404 that is not an Ollama JSON error). The chosen transport is remembered for the rest of the session, keyed by endpoint. The OpenAI-compatible provider never probes `/api/chat`. Model listing and the connection test stay on `GET /v1/models` for both providers.

## Considered Options

- Stay on `/v1/chat/completions` only. Simpler, but cannot set `num_ctx` or reliably disable thinking.
- Switch Ollama entirely to `/api/chat`. Faster path to the native options, but breaks users whose Ollama is reached through a proxy that only exposes `/v1`.
- Dual protocol with fallback (chosen). Keeps one settings model and still works when native chat is unavailable.

## Consequences

Native rewrite requests omit `keep_alive` so the current model stays loaded for the user's Ollama residency setting. Before each Ollama rewrite, models this app used earlier in the session are unloaded with native `/api/ps` and `/api/chat` (`keep_alive: 0`) so switching models does not exhaust laptop memory. Models loaded by other clients on the same server are left alone. Flash attention and KV-cache quantization remain server environment variables; they cannot be set from either API.

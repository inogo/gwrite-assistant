# gwrite-assistant

A local-first GNOME writing assistant that rewrites selected text with a configured AI model and copies the result back to the clipboard.

## Language

**Provider**:
The user-facing backend choice in settings: a local Ollama server, or any other OpenAI-compatible server.
_Avoid_: Transport, client, API

**Transport**:
The wire protocol used for a rewrite request: Ollama's native chat API, or the OpenAI-compatible chat completions API.
_Avoid_: Provider, backend

**Rewrite Request**:
One attempt to send the current source text and chosen style to the model and produce a rewrite.
_Avoid_: Job, call, generation

**Cancel**:
Stopping the in-flight rewrite request with no replacement, leaving the user free to edit the source text.
_Avoid_: Abort, stop, dismiss

**Supersede**:
Starting a new rewrite request that cancels the in-flight one, typically because the user picked a different style.
_Avoid_: Restart, replace, retry

**Partial Stream**:
The cleaned rewrite text shown live while tokens are still arriving, before the request has finished.
_Avoid_: Preview, draft, buffer

**Rewrite Result**:
The finished rewritten text after a rewrite request completes successfully.
_Avoid_: Output, completion, response

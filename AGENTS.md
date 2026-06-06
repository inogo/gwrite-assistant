# AGENTS.md

Guidance for coding agents working on `gwrite-assistant-gjs`.

## Project intent

Small GNOME desktop writing assistant. MVP scope:

- Read selected text from primary selection or clipboard
- Send to a configured OpenAI-compatible endpoint (Ollama by default)
- Parse a single `<rewrite>…</rewrite>` result
- Show a native rewrite window with style selector
- Copy result back to clipboard

Keep the app local-first, privacy-conscious, and simple.

## Architecture

Layered structure under `src/`:

- `app.js` — startup and application lifecycle
- `cli.js` — command-line parsing
- `config.js` — GSettings persistence and validation
- `defaults.js` — app identity and tuneable constants
- `i18n.js` — translation wrapper (passthrough today)
- `prompt.js`, `promptContent.js`, `model.js`, `error.js` — core logic
- `llm/openai.js` — OpenAI-compatible HTTP client (libsoup-3)
- `services/clipboard.js` — clipboard access
- `ui/` — GTK/libadwaita widgets

Keep business logic out of UI modules when practical.

## Config (GSettings)

Schema: `data/io.github.inogo.GwriteAssistant.gschema.xml`

When adding keys:

- Provide a sensible `<default>` in the schema
- Mirror the default in `AppConfig.default()`
- Add validation in `AppConfig.validate()` only when rejection is warranted
- Add a test in `tests/config.spec.js`

No migration from the Rust app's TOML config — this is a fresh GSettings store.

## GTK / GNOME notes

- UI work stays on the main thread
- HTTP uses async libsoup (`send_and_read_async` via `Gio._promisify`)
- Clipboard: primary selection first, clipboard second
- Rewrite popup uses `notify::is-active` one-shot for initial clipboard read (not `map`)
- Minimum libadwaita 1.5 / GNOME 46

### HIG widget preferences

- `Gtk.DropDown` for style selector (not ComboBoxText)
- `Adw.Banner` for remote endpoint warning; `set_revealed(false)` to hide
- Actions in `Gtk.ActionBar` via `Adw.ToolbarView.add_bottom_bar()`
- `suggested-action` follows workflow state (Rewrite first, then Copy)
- `dim-label` only on idle/confirmatory status text
- `Adw.Clamp` max 600px in utility windows
- `card` class on read-only result panel
- Model field: editable `Adw.EntryRow` + `Gtk.MenuButton` suffix popover

## Prompt conventions

Do not regress without reason:

- XML `<rewrite>` tags, not JSON
- `</rewrite>` stop sequence; four-strategy `parseRewrite` extraction
- `<source_text>` delimiter with `sanitizeInput` neutralising `</source_text>` and `</rewrite>`
- Prompt-injection defence in system and user prompts
- Concrete `STYLE_*` strings in `promptContent.js`

## Testing

```bash
meson test -C _build
```

Add focused unit tests in `tests/*.spec.js` for parsing, validation, and pure helpers. Avoid fragile UI automation unless requested.

## UI text

All user-visible strings go through `i18n()`. Sentence case, conversational tone, provider-agnostic ("AI model" not "Ollama" in general UI).

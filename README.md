# gwrite-assistant

`gwrite-assistant` is a native GNOME writing assistant built with Rust, GTK 4, and libadwaita.

The current MVP focuses on a privacy-first local workflow:

1. Select text in another application.
2. Run `gwrite-assistant --rewrite-selection`.
3. The app reads the primary selection or clipboard.
4. It sends the text to a local Ollama endpoint.
5. It shows several rewrite variants in a native popup.
6. You choose one, and the app copies it back to the clipboard.

The app is designed for local-only use by default and warns when the configured endpoint is not `localhost`.

## Current Status

Implemented today:

- Native GTK/libadwaita application shell
- Settings window
- `--rewrite-selection` CLI mode
- Clipboard and primary-selection reading
- Ollama integration over local HTTP
- Structured JSON parsing for rewrite variants
- Popup chooser with keyboard shortcuts
- Local config persistence
- Focused unit tests for prompt, parsing, config validation, and CLI behavior

Not implemented yet:

- Global shortcut registration through desktop portals
- Direct text replacement in other apps
- `llama.cpp` backend support
- Packaging metadata such as a desktop file and icon

## Prerequisites

Fedora 44 packages used for development:

```bash
sudo dnf install gtk4-devel libadwaita-devel glib2-devel meson
```

Rust toolchain:

```bash
rustc --version
cargo --version
```

Ollama:

- Running locally, usually at `http://localhost:11434`
- At least one installed model, for example `mistral:latest`

## Running The App

Open the settings window:

```bash
cargo run
```

Open the rewrite-selection flow:

```bash
cargo run -- --rewrite-selection
```

## How The Rewrite Flow Works

- The app tries the primary selection first.
- If that is unavailable, it falls back to the regular clipboard.
- It sends the selected text to Ollama with a prompt that asks for strict JSON output.
- The UI shows the returned variants.
- You can activate a choice with the mouse, `Enter`, or number keys `1` through `5`.
- The selected variant is copied to the clipboard and the app shows a paste notification.

If no selection is available, copy the text first and try again.

## Configuration

The settings UI currently stores:

- Ollama endpoint
- model name
- variant count
- default rewrite mode

The config file is stored in the standard XDG config directory for the app.

Example defaults:

- Endpoint: `http://localhost:11434`
- Model: `mistral:latest`
- Variants: `4`
- Rewrite mode: `clarity`

## Development Commands

Format, lint, and test:

```bash
cargo fmt
cargo clippy --all-targets -- -D warnings
cargo test
```

## Project Layout

```text
src/
  app.rs               GTK/libadwaita application startup
  cli.rs               command-line argument parsing
  config.rs            persisted settings and endpoint validation
  error.rs             app error types
  model.rs             shared data models
  prompt.rs            LLM prompt construction
  llm/
    mod.rs             rewrite service interface
    ollama.rs          Ollama HTTP client and response parsing
  services/
    clipboard.rs       clipboard and primary-selection access
  ui/
    popup.rs           rewrite popup and selection UI
    settings.rs        settings window
```

## Design Constraints

- Keep user text local by default.
- Do not log selected text.
- Prefer simple architecture over clever abstractions.
- Treat Wayland text injection as out of scope for the MVP.
- Keep the core logic testable and the GTK UI relatively thin.

## Next Good Steps

- Add a desktop file and icon
- Add a GNOME custom keyboard shortcut for `gwrite-assistant --rewrite-selection`
- Improve JSON failure handling when a model returns malformed output
- Add a fake-client integration test for the rewrite pipeline

## Agent Documentation

If you are working on this project as an AI coding agent, also read `AGENTS.md`.

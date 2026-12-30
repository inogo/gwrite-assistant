# gwrite-assistant

`gwrite-assistant` is a native GNOME writing assistant built with Rust, GTK 4, and libadwaita.

The current MVP focuses on a privacy-first local workflow:

1. Select text in another application.
2. Run `gwrite-assistant --rewrite-selection`.
3. The app reads the primary selection or clipboard.
4. It sends the text to your configured AI model (a local Ollama server by default).
5. It shows one rewritten version in a native popup with editable source text.
6. You edit the text, pick a style, rewrite, and copy the result to the clipboard.

The app defaults to a local Ollama endpoint. A privacy warning is shown when a remote server is configured, since your text would be sent there.

## Current Status

Implemented:

- Native GTK/libadwaita application shell
- Settings window
- `--rewrite-selection` CLI mode
- Clipboard and primary-selection reading
- Ollama and OpenAI-compatible providers, with a provider selector
- Native Ollama `/api/chat` for rewrites when available (falls back to `/v1/chat/completions`)
- Streamed rewrite output, with Cancel and style-change superseding
- Server-backed model picker in settings (lists models from `/v1/models`) alongside a free-text model field
- XML tag extraction (`<rewrite>…</rewrite>`) for a single rewrite result
- Rewrite popup with `gtk::DropDown` style selector and keyboard shortcuts
- `adw::Banner` endpoint warning that collapses when not needed
- `gtk::ActionBar` bottom toolbar with dynamic button emphasis
- `adw::Clamp` content width constraint for comfortable reading
- Local config persistence
- App version in the settings header, `--version`, and `CHANGELOG.md`
- Focused unit tests for prompt, parsing, config validation, and CLI behavior

Not implemented yet:

- Global shortcut registration through desktop portals
- Direct text replacement in other apps
- `llama.cpp` backend support
- Flathub publication (local Flatpak packaging is available; see below)

## Supported Distributions

Requires **libadwaita ≥ 1.5 / GNOME 46** at runtime.

| Distribution | Minimum version |
|---|---|
| Fedora | 40+ |
| Ubuntu | 24.04 LTS+ |

Ubuntu 22.04 LTS (libadwaita 1.0) and Pop!_OS 22.04 are not supported.

## Prerequisites

Fedora packages (tested on Fedora 44):

```bash
sudo dnf install gtk4-devel libadwaita-devel glib2-devel
```

Ubuntu 24.04 LTS packages:

```bash
sudo apt install libgtk-4-dev libadwaita-1-dev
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

From the repository root, during development, open the settings window:

```bash
make run
# or: cargo run
```

Open the rewrite-selection flow:

```bash
make rewrite
# or: cargo run -- --rewrite-selection
```

Print the app version:

```bash
cargo run -- --version
```

The settings window also shows the version under the title.

## Native Install

Build a release binary and install it for your user account. This puts
`gwrite-assistant` on your `PATH` and adds the app to the GNOME menu.

From the repository root:

```bash
make install
```

That installs into `~/.local`. Override the prefix with `make install PREFIX=/usr/local`
if you need a different location.

`~/.local/bin` must be on your `PATH`. On Fedora and Ubuntu it usually is after you log
in again. Check with `command -v gwrite-assistant`.

Then run:

```bash
gwrite-assistant
gwrite-assistant --rewrite-selection
gwrite-assistant --version
```

To reinstall after a code change, run `make install` again. It overwrites the
previous binary, desktop file, icons, and AppStream metadata.

### Keyboard shortcut (native install)

The app does not register a global shortcut itself. Add one in GNOME:

1. Open **Settings → Keyboard → Keyboard Shortcuts → Custom Shortcuts**.
2. Click **Add** and set a name, for example `Gwrite Assistant`.
3. Set **Command** to `gwrite-assistant --rewrite-selection`.
4. Assign a key combination (for example **Super+Shift+R**). Avoid combos already used by other apps.

### Uninstall (native install)

```bash
make uninstall
```

Settings stay in `~/.config/gwriteassistant/config.toml` unless you delete that file.

If you also installed the Flatpak, remove that separately; see
[flatpak/README.md](flatpak/README.md). A leftover copy in `~/.local` can hide the
Flatpak, because `~/.local/bin` and `~/.local/share/applications` are searched first.

## How The Rewrite Flow Works

- The app tries the primary selection first.
- If that is unavailable, it falls back to the regular clipboard.
- It pre-fills the rewrite window from the primary selection or clipboard when available, and rewrites automatically if text was found.
- You can edit the text directly in the popup, choose a style (clarity, formal, friendly, shorter, grammar), and click **Rewrite** or press `Ctrl+Enter`. Changing the style triggers a new rewrite.
- The rewrite appears live in the result panel as the model generates it. **Copy** stays disabled until the rewrite finishes.
- While a rewrite is running, **Rewrite** becomes **Cancel**. Cancel stops the request, clears the result, and lets you edit the text again. Picking a different style cancels the current rewrite and starts a new one. Closing the window also stops an in-flight rewrite.
- **Copy** copies the result to the clipboard and shows a paste notification.

If no selection is available, copy the text first and try again.

## Providers

The app works with more than one backend:

- **Ollama** (default) — local, no API key. Rewrites prefer Ollama's native
  `/api/chat` endpoint so the app can cap the context window and turn thinking
  off. If that path is not available, it falls back to Ollama's OpenAI-compatible
  `/v1/chat/completions` endpoint. The default `http://localhost:11434` works
  without extra setup. Model listing still uses `/v1/models`. Before each
  rewrite, the app unloads models it used earlier in this session, so switching
  models does not keep several copies resident. Models loaded by other apps on
  the same Ollama server are left alone.
- **OpenAI-compatible** — any other server that speaks the OpenAI API (OpenAI itself,
  OpenRouter, vLLM, and similar). Select it in settings and enter the server address and
  an API key.

`llama.cpp` is planned as an additional provider option.

You pick the provider in the settings window. When a remote (non-local) server is
configured, the app warns you that your text will be sent there.

## Configuration

The settings UI stores:

- provider (Ollama or OpenAI-compatible)
- server address (endpoint)
- API key (for OpenAI-compatible providers)
- model name (type it in, or pick from the server's model list via the dropdown next to the field)
- default rewrite style

The native app stores its config at `~/.config/gwriteassistant/config.toml`. The Flatpak
stores a separate copy at
`~/.var/app/io.github.inogo.GwriteAssistant/config/gwriteassistant/config.toml`.
Note that the API key is saved in plain text in that file.

Example defaults:

- Provider: `ollama`
- Endpoint: `http://localhost:11434`
- Model: `mistral:latest`
- Default style: `clarity`

## Flatpak (local install)

To build a user Flatpak for your own machines (install here, copy a bundle elsewhere),
see [flatpak/README.md](flatpak/README.md). That covers installing `flatpak` and
`flatpak-builder` on the host, runtimes, the build command, bundling for another PC, and
how to reach a host Ollama instance from the sandbox.

Quick start from the repository root (after host tools and runtimes — see
[flatpak/README.md](flatpak/README.md)):

```bash
# Fedora example: sudo dnf install flatpak flatpak-builder
flatpak install flathub org.gnome.Platform//50 org.gnome.Sdk//50 org.freedesktop.Sdk.Extension.rust-stable//25.08
make flatpak
make flatpak-run
```

### Keyboard shortcut (Flatpak)

The app does not register a global shortcut itself. Add one in GNOME:

1. Open **Settings → Keyboard → Keyboard Shortcuts → Custom Shortcuts**.
2. Click **Add** and set a name, for example `Gwrite Assistant`.
3. Set **Command** to:

   ```bash
   flatpak run io.github.inogo.GwriteAssistant --rewrite-selection
   ```

4. Assign a key combination (for example **Super+Shift+R**). Avoid combos already used by other apps.

To use it: select text in any app, press your shortcut, then edit or rewrite in the popup. The app reads the primary selection first, then the clipboard.

If you installed the Flatpak with `--user`, `flatpak run` still works; you do not need a different command.

To uninstall the Flatpak:

```bash
flatpak uninstall --user io.github.inogo.GwriteAssistant
```

Add `--delete-data` if you also want to remove the Flatpak settings. Full cleanup,
including build leftovers, is in [flatpak/README.md](flatpak/README.md).

Desktop metadata lives under `data/` (`*.desktop`, `*.metainfo.xml`, icons).

## Version And Changelog

The app version lives in `Cargo.toml`. The settings header, `--version`, and
AppStream metadata all read from that value (directly or through `make bump`).

See what changed in [CHANGELOG.md](CHANGELOG.md):

```bash
make changelog
make version
```

To prepare a release:

1. Write the user-facing notes under `## [Unreleased]` in `CHANGELOG.md`.
2. Run `make bump NEW_VERSION=0.2.0` (use the next version number).
3. Rebuild or reinstall so the running app picks up the new version.

`make bump` updates `Cargo.toml`, `Cargo.lock`, `CHANGELOG.md`, and
`data/io.github.inogo.GwriteAssistant.metainfo.xml`.

## Development Commands

List every helper:

```bash
make help
```

Format, lint, and test:

```bash
make check
```

The same checks without Make:

```bash
cargo fmt
cargo clippy --all-targets -- -D warnings
cargo test
```

## Project Layout

```text
CHANGELOG.md           release notes
GLOSSARY.md            domain terms
Makefile               build, install, Flatpak, and version helpers
docs/adr/              architecture decision records
scripts/
  bump-version.py      stamps a new version across project files
src/
  app.rs               GTK/libadwaita application startup
  cli.rs               command-line argument parsing
  config.rs            persisted settings and endpoint validation
  defaults.rs          hardcoded app identity, sampling, and HTTP timeout constants
  error.rs             app error types
  i18n.rs              translation wrapper
  model.rs             shared data models
  prompt.rs            LLM prompt construction and language detection
  prompt_content.rs    LLM prompt strings and user prompt template
  llm/
    mod.rs             rewrite service, transport selection, and session cache
    http.rs            shared HTTP agent and error helpers
    ollama.rs          native Ollama `/api/chat` streaming client
    openai.rs          OpenAI-compatible HTTP client and response parsing
    stream.rs          cancellation token and live rewrite-tag filter
  services/
    clipboard.rs       clipboard and primary-selection access
  ui/
    popup.rs           rewrite popup with style selector
    settings.rs        settings window
data/
  io.github.inogo.GwriteAssistant.desktop
  io.github.inogo.GwriteAssistant.metainfo.xml
  icons/hicolor/       application icons
flatpak/
  io.github.inogo.GwriteAssistant.yml
  README.md            local Flatpak build instructions
```

## Design Constraints

- Keep user text local by default.
- Do not log selected text.
- Prefer simple architecture over clever abstractions.
- Treat Wayland text injection as out of scope for the MVP.
- Keep the core logic testable and the GTK UI relatively thin.

## Next Good Steps

- Add a GNOME custom keyboard shortcut for `gwrite-assistant --rewrite-selection`
- Improve XML tag failure handling when a model returns malformed output
- Add a fake-client integration test for the rewrite pipeline

## Agent Documentation

If you are working on this project as an AI coding agent, also read `AGENTS.md`.
Domain terms live in `GLOSSARY.md`. The dual-protocol Ollama decision is recorded
in `docs/adr/0001-dual-protocol-ollama-transport.md`.

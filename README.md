<p align="center">
  <img src="data/icons/hicolor/128x128/apps/io.github.inogo.GwriteAssistant.png" alt="Gwrite Assistant icon" width="96" height="96">
</p>

<h1 align="center">Gwrite Assistant</h1>

<p align="center">
  A small, privacy-first GNOME writing assistant built with Rust, GTK 4, and libadwaita.
</p>

<p align="center">
  <a href="https://github.com/inogo/gwrite-assistant/actions/workflows/ci.yml">
    <img src="https://github.com/inogo/gwrite-assistant/actions/workflows/ci.yml/badge.svg" alt="CI">
  </a>
  <a href="LICENSE">
    <img src="https://img.shields.io/badge/license-ISC-blue.svg" alt="License: ISC">
  </a>
  <img src="https://img.shields.io/badge/GTK-4%20%2F%20libadwaita%201.5%2B-4a86cf.svg" alt="GTK 4 / libadwaita 1.5+">
  <img src="https://img.shields.io/badge/rust-1.92%2B-orange.svg" alt="Rust 1.92+">
</p>

<p align="center">
  <img src="docs/screenshots/popup.png" alt="Gwrite Assistant rewrite popup" width="540">
</p>

**Gwrite Assistant** lets you rewrite text from any application using a local [Ollama](https://ollama.com/) server or any OpenAI-compatible API, directly from a native GNOME popup.

1. Select text in any application.
2. Trigger `gwrite-assistant --rewrite-selection` (for example via a GNOME keyboard shortcut).
3. The app reads the primary selection (or falls back to the clipboard) and streams a rewrite.
4. Edit the text, switch styles, and click **Copy** to put the result back on your clipboard.

The app defaults to a local Ollama endpoint (`http://localhost:11434`). When a remote server is configured, a warning banner reminds you that your text will leave your machine.

## Features

- **Native GNOME UI** built with GTK 4 and libadwaita (following GNOME HIG conventions).
- **Local-first & privacy-conscious**: defaults to local Ollama, never logs selected text, and warns clearly for non-localhost endpoints.
- **Multiple backends**:
  - **Ollama** (default) — uses native `/api/chat` when available (with automatic fallback to `/v1/chat/completions`), disables thinking where supported, caps context size on laptops, and unloads models previously loaded by this app when you switch models.
  - **OpenAI-compatible** — works with OpenAI, OpenRouter, vLLM, and other `/v1/chat/completions` endpoints.
- **Five built-in rewrite styles**: clarity, formal, friendly, shorter, and grammar.
- **Live streaming output** with Cancel support, style-change superseding, and `Ctrl+Enter` shortcut.
- **Server-backed model picker** in settings alongside a free-text model field.
- **Primary selection with clipboard fallback** so it works reliably across Wayland apps.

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

Rust toolchain (**1.92+**):

```bash
rustc --version
cargo --version
```

Ollama (for the default local setup):

- Running locally, usually at `http://localhost:11434`
- At least one installed model, for example `mistral:latest`

## Installation

### Native install (user account)

Build a release binary and install it for your user account. This puts `gwrite-assistant` on your `PATH` and adds the app to the GNOME menu.

From the repository root:

```bash
make install
```

That installs into `~/.local`. Override the prefix with `make install PREFIX=/usr/local` if you need a different location.

`~/.local/bin` must be on your `PATH` (on Fedora and Ubuntu it usually is after logging in again; verify with `command -v gwrite-assistant`).

Then run:

```bash
gwrite-assistant
gwrite-assistant --rewrite-selection
gwrite-assistant --version
```

To reinstall after a code change, run `make install` again. It overwrites the previous binary, desktop file, icons, and AppStream metadata.

#### Keyboard shortcut (native install)

The app does not register a global shortcut itself. Add one in GNOME:

1. Open **Settings → Keyboard → Keyboard Shortcuts → Custom Shortcuts**.
2. Click **Add** and set a name, for example `Gwrite Assistant`.
3. Set **Command** to `gwrite-assistant --rewrite-selection`.
4. Assign a key combination (for example **Super+Shift+R**). Avoid combos already used by other apps.

#### Uninstall (native install)

```bash
make uninstall
```

Settings stay in `~/.config/gwriteassistant/config.toml` unless you delete that file.

If you also installed the Flatpak, remove that separately; see [flatpak/README.md](flatpak/README.md). A leftover copy in `~/.local` can hide the Flatpak, because `~/.local/bin` and `~/.local/share/applications` are searched first.

### Flatpak (local build)

To build a user Flatpak for your own machines (install locally or export a `.flatpak` bundle for another computer), see [flatpak/README.md](flatpak/README.md). That guide covers host tools, runtimes, bundling, and connecting to a host Ollama instance from the sandbox.

Quick start from the repository root:

```bash
# Fedora example: sudo dnf install flatpak flatpak-builder
flatpak install flathub org.gnome.Platform//50 org.gnome.Sdk//50 org.freedesktop.Sdk.Extension.rust-stable//25.08
make flatpak
make flatpak-run
```

#### Keyboard shortcut (Flatpak)

1. Open **Settings → Keyboard → Keyboard Shortcuts → Custom Shortcuts**.
2. Click **Add** and set a name, for example `Gwrite Assistant`.
3. Set **Command** to:

   ```bash
   flatpak run io.github.inogo.GwriteAssistant --rewrite-selection
   ```

4. Assign a key combination (for example **Super+Shift+R**). Avoid combos already used by other apps.

If you installed the Flatpak with `--user`, `flatpak run` still works; you do not need a different command.

To uninstall the Flatpak:

```bash
flatpak uninstall --user io.github.inogo.GwriteAssistant
```

Add `--delete-data` if you also want to remove the Flatpak settings. Full cleanup, including build leftovers, is in [flatpak/README.md](flatpak/README.md).

## How The Rewrite Flow Works

- The app tries the primary selection first and falls back to the regular clipboard if unavailable.
- It pre-fills the rewrite window when text is found and starts rewriting automatically.
- You can edit the text directly in the popup, choose a style (`clarity`, `formal`, `friendly`, `shorter`, `grammar`), and click **Rewrite** or press `Ctrl+Enter`. Changing the style triggers a new rewrite.
- The rewrite appears live in the result panel as the model generates it. **Copy** stays disabled until the rewrite finishes.
- While a rewrite is running, **Rewrite** becomes **Cancel**. Cancel stops the request, clears the result, and lets you edit the text again. Picking a different style cancels the current rewrite and starts a new one. Closing the window also stops an in-flight rewrite.
- **Copy** copies the result to the clipboard and shows a desktop notification.

If no selection is available, copy the text first and try again.

## Providers & Configuration

The settings window (`gwrite-assistant`) stores:

- **Provider**: Ollama (default) or OpenAI-compatible
- **Server address**: base endpoint URL (defaults to `http://localhost:11434`)
- **API key**: for OpenAI-compatible providers
- **Model**: type a model name, or pick from the server’s `/v1/models` list via the dropdown button
- **Default rewrite style**: defaults to `clarity`

Config file locations:

- Native install: `~/.config/gwriteassistant/config.toml`
- Flatpak: `~/.var/app/io.github.inogo.GwriteAssistant/config/gwriteassistant/config.toml`

Note that the API key is saved in plain text in that file.

### Provider details

- **Ollama** (default) — local, no API key. Rewrites prefer Ollama's native `/api/chat` endpoint so the app can cap the context window and turn thinking off, falling back to `/v1/chat/completions` if that path is unavailable. Model listing uses `/v1/models`. Before each rewrite, the app unloads models it used earlier in this session so switching models does not keep several copies resident; models loaded by other apps are left alone.
- **OpenAI-compatible** — any server that speaks `/v1/chat/completions` (OpenAI, OpenRouter, vLLM, etc.). Select it in settings and enter your server address and API key.

## Development

Run from the repository root without installing:

```bash
make run        # open the settings window (cargo run)
make rewrite    # open the rewrite-selection popup (cargo run -- --rewrite-selection)
make check      # cargo fmt --check, clippy -D warnings, and cargo test
make help       # list all Makefile targets
```

Without Make:

```bash
cargo fmt --check
cargo clippy --all-targets -- -D warnings
cargo test
```

### Version and changelog

The app version lives in `Cargo.toml`. The settings header, `--version`, and AppStream metadata all read from that value (directly or through `make bump`). See [CHANGELOG.md](CHANGELOG.md) for release notes:

```bash
make version
make changelog
```

To prepare a release:

1. Write user-facing notes under `## [Unreleased]` in `CHANGELOG.md`.
2. Run `make bump NEW_VERSION=0.2.0` (updates `Cargo.toml`, `Cargo.lock`, `CHANGELOG.md`, and `data/io.github.inogo.GwriteAssistant.metainfo.xml`).
3. Rebuild or reinstall so the running app picks up the new version.

## Project Layout

```text
.github/               CI workflow, issue templates, and PR template
CHANGELOG.md           release notes
CONTRIBUTING.md        contributor guide
GLOSSARY.md            domain terms
Makefile               build, install, Flatpak, and version helpers
docs/
  adr/                 architecture decision records
  screenshots/         application screenshots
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
  icons/               SVG source and hicolor PNG application icons
flatpak/
  io.github.inogo.GwriteAssistant.yml
  README.md            local Flatpak build instructions
```

## Roadmap

Planned or under consideration:

- `llama.cpp` provider option
- Global shortcut registration through desktop portals
- Flathub publication
- Direct text replacement in other apps (currently out of scope in favor of clipboard copy)

## Contributing

Contributions are welcome! See [CONTRIBUTING.md](CONTRIBUTING.md) for setup instructions, checks, and project conventions.

If you are working on this project with an AI coding agent, see `AGENTS.md`, `GLOSSARY.md`, and `docs/adr/0001-dual-protocol-ollama-transport.md`.

## License

Licensed under the [ISC License](LICENSE).

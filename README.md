# gwrite-assistant

Native GNOME writing assistant in GJS (GTK 4 + libadwaita).

The Rust implementation is archived on the [`rust-port`](https://github.com/inogo/gwrite-assistant/tree/rust-port) branch. Active development of the GJS port is on [`gjs-port`](https://github.com/inogo/gwrite-assistant/tree/gjs-port).

Select text in another app, run `gwrite-assistant --rewrite-selection`, edit and rewrite with your configured AI model, then copy the result to the clipboard.

## Requirements

- libadwaita ≥ 1.5 (GNOME 46+)
- GJS, libsoup 3, Meson

**Fedora 40+:**

```bash
sudo dnf install gjs libadwaita libsoup3 meson gtk4-devel libadwaita-devel
```

**Ubuntu 24.04 LTS:**

```bash
sudo apt install gjs libadwaita-1-dev libsoup-3.0-dev meson libgtk-4-dev
```

## Build and install

```bash
meson setup _build -Dprefix=~/.local
meson compile -C _build
meson install -C _build
```

Ensure `~/.local/bin` is on your `PATH`.

## Development

There is no JavaScript compile step — Meson only compiles the GSettings schema and
installs files. For day-to-day work you can run directly from the source tree without
reinstalling after every edit.

**First-time setup** (once per clone):

```bash
meson setup _build -Dprefix=~/.local
meson compile -C _build
```

**Run from source** (pick up `src/` changes immediately):

```bash
GSETTINGS_SCHEMA_DIR=_build/data gjs -m src/main.js
GSETTINGS_SCHEMA_DIR=_build/data gjs -m src/main.js -- --rewrite-selection
```

`GSETTINGS_SCHEMA_DIR` points at the compiled schema in the build directory. Installed
runs (`gwrite-assistant` from `~/.local/bin`) do not need it.

**Logging** (default: `info` — shows messages like "Listing models"):

```bash
GWRITE_LOG=info GSETTINGS_SCHEMA_DIR=_build/data gjs -m src/main.js
GWRITE_LOG=debug GSETTINGS_SCHEMA_DIR=_build/data gjs -m src/main.js   # HTTP details
GWRITE_LOG=error GSETTINGS_SCHEMA_DIR=_build/data gjs -m src/main.js   # errors only
```

GJS hides `console.info`/`console.debug` by default; the app's `log` module routes
info-level messages through `console.log` so they appear without `G_MESSAGES_DEBUG`.
For raw `console.info`/`console.debug`, use `G_MESSAGES_DEBUG=Gjs-Console` instead.

**When to rebuild or reinstall:**

| You changed | Run |
|---|---|
| JavaScript under `src/` | Nothing — re-run `gjs -m src/main.js` |
| `data/*.gschema.xml` | `meson compile -C _build` |
| Desktop file, icons, or metainfo | `meson install -C _build` |
| Want `gwrite-assistant` on your `PATH` or a desktop launcher | `meson install -C _build` |

## Usage

Open settings:

```bash
gwrite-assistant
```

Rewrite selected text:

```bash
gwrite-assistant --rewrite-selection
```

Add a GNOME custom shortcut with command `gwrite-assistant --rewrite-selection` for quick access.

## Configuration

Settings are stored with GSettings under schema `io.github.inogo.GwriteAssistant`:

- Provider (Ollama or OpenAI-compatible)
- Server address
- API key (plain text on disk — shown in settings)
- Model name
- Default rewrite style

View with:

```bash
gsettings list-recursively io.github.inogo.GwriteAssistant
```

Flatpak config lives at `~/.var/app/io.github.inogo.GwriteAssistant/config/glib-2.0/settings/`.

## Tests

```bash
meson test -C _build
```

Or run a single spec:

```bash
GSETTINGS_SCHEMA_DIR=_build/data gjs -m tests/run-spec.js tests/cli.spec.js
```

53 unit tests cover CLI parsing, config validation, prompts, clipboard helpers, and LLM response parsing.

## Flatpak

See [flatpak/README.md](flatpak/README.md).

## Project layout

```text
src/
  main.js, app.js, cli.js, config.js, model.js
  prompt.js, promptContent.js
  llm/openai.js          # libsoup-3 HTTP client
  services/clipboard.js
  ui/settings.js, ui/popup.js
tests/                   # TAP unit tests via run-spec.js
data/                    # desktop, metainfo, icons, gschema
flatpak/
```

## Agent documentation

See [AGENTS.md](AGENTS.md) for coding conventions when working on this project.

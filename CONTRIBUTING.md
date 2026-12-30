# Contributing to Gwrite Assistant

Contributions are welcome — bug reports, documentation improvements, and pull requests are all appreciated.

## Getting Started

1. Install the GTK 4 and libadwaita development headers for your distribution (see [Prerequisites](README.md#prerequisites)) and a Rust toolchain (1.92 or newer).
2. Clone the repository and verify your environment:

```bash
make check
```

3. Run the app locally:

```bash
make run      # opens the settings window
make rewrite  # opens the rewrite-selection popup
```

## Before Opening a Pull Request

Run the full check suite:

```bash
make check
```

This runs `cargo fmt --check`, `cargo clippy --all-targets -- -D warnings`, and `cargo test`.

If you modified files under `data/`, also validate the desktop entry and AppStream metadata:

```bash
desktop-file-validate data/io.github.inogo.GwriteAssistant.desktop
appstreamcli validate --no-net data/io.github.inogo.GwriteAssistant.metainfo.xml
```

## Project Conventions

- **Keep it simple and local-first.** Prefer clear, readable code over heavy abstractions. Never log or persist selected user text.
- **Keep UI code thin.** Put prompt construction, response parsing, config validation, and backend helpers into testable modules outside `src/ui/`.
- **Minimum platform floor.** Keep `libadwaita` at `v1_5` (GNOME 46 / Ubuntu 24.04 LTS) and stick to base GTK 4.0 APIs unless discussed first.
- **Translations.** Wrap every user-visible string with `crate::i18n::i18n("…")`.
- **Config compatibility.** New fields on `AppConfig` must have serde defaults matching `AppConfig::default()` and a test loading an older config format so upgrades never break existing settings.
- **Changelog & docs.** For user-visible changes, add a bullet under `## [Unreleased]` in `CHANGELOG.md` and update `README.md` if needed.

For deeper architecture notes and UI conventions, see `AGENTS.md`, `GLOSSARY.md`, and `docs/adr/`.

## Reporting Bugs

Please open an issue using the bug report template and include your Linux distribution, GNOME version, install method, and app version (`gwrite-assistant --version`). Do not include private text or API keys in reports.

## License

By contributing, you agree that your contributions will be licensed under the [ISC License](LICENSE).

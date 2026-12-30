# Changelog

All notable changes to this project will be documented in this file.

The format is based on [Keep a Changelog](https://keepachangelog.com/en/1.1.0/),
and this project adheres to [Semantic Versioning](https://semver.org/spec/v2.0.0.html).

Write upcoming notes under **Unreleased**. When you are ready to ship, run
`make bump NEW_VERSION=x.y.z`. That stamps this file and updates the version in
`Cargo.toml`, `Cargo.lock`, and the AppStream metadata.

## [Unreleased]

### Added

- App version in the settings window header and `--version`
- Changelog and `make bump` so a release updates every version field together

## [0.1.0] - 2026-12-30

### Added

- Native GTK/libadwaita rewrite popup and settings window
- `--rewrite-selection` CLI mode, with primary-selection then clipboard fallback
- Ollama and OpenAI-compatible providers
- Streamed rewrites with Cancel, plus native Ollama `/api/chat` when available
- Server-backed model picker in settings
- Local config persistence
- Local Flatpak packaging for personal installs

[Unreleased]: https://github.com/inogo/gwrite-assistant/compare/v0.1.0...HEAD
[0.1.0]: https://github.com/inogo/gwrite-assistant/releases/tag/v0.1.0

# AGENTS.md

This file provides persistent project guidance for coding agents working on `gwrite-assistant`.

## Project Intent

`gwrite-assistant` is a small GNOME desktop writing assistant.

Its MVP is intentionally narrow:

- read selected text from primary selection or clipboard
- send it to a local Ollama endpoint
- parse a single structured rewrite result
- show a small native rewrite window with a style selector
- copy the result back to the clipboard

Keep the app local-first, privacy-conscious, and simple.

## Audience And Tone

The human author is new to Rust and GNOME.

When the user shows uncertainty:

- explain trade-offs briefly
- recommend the simplest sound option
- avoid jargon when a plain explanation will do
- prefer readable code over maximal abstraction

Do not optimize for cleverness. Optimize for clarity and maintainability.

## Architecture Guidance

Keep a layered structure:

- `src/app.rs`: startup and application lifecycle
- `src/cli.rs`: command-line parsing
- `src/config.rs`: config persistence and validation
- `src/i18n.rs`: translation wrapper — all user-visible strings go through here
- `src/prompt.rs`, `src/model.rs`, `src/error.rs`: core logic types
- `src/llm/`: model backends and response parsing
- `src/services/`: platform services such as clipboard access
- `src/ui/`: GTK/libadwaita widgets and interaction glue

Prefer keeping business logic out of GTK widgets when practical.

## Implementation Preferences

- Prefer straightforward synchronous or lightly async designs over complex async stacks.
- Introduce traits only when they clearly improve testability or backend separation.
- Keep UI code thin and move parsing, validation, and prompt logic into testable modules.
- Avoid logging or persisting selected user text.
- Warn clearly if text may leave the local machine.
- Every user-visible string must be wrapped with `crate::i18n::i18n("…")`. This includes UI labels, button text, status messages, toast notifications, and error messages shown to the user. Log messages and internal string literals do not need wrapping.

## GTK And GNOME Notes

- GTK UI work should stay on the main thread.
- Use background work only for blocking operations such as HTTP calls.
- Clipboard behavior varies across applications and Wayland sessions, so preserve the current fallback behavior:
 - primary selection first
 - clipboard second
 - instruct the user to copy manually if needed
- Do not add direct text injection into other apps unless explicitly requested.

### Platform Requirements

- Minimum libadwaita 1.5 (GNOME 46 / Ubuntu 24.04 LTS). Keep `features = ["v1_5"]` in
  `Cargo.toml` and do not introduce APIs above that floor without explicit justification.
- Supported distributions: Fedora 40+, Ubuntu 24.04 LTS+.
- Ubuntu 22.04 LTS and Pop!_OS 22.04 are not supported (libadwaita 1.0, incompatible).

### GNOME HIG Widget Preferences

Decisions made during a UI audit. Do not regress these without a deliberate reason.

- Use `gtk::DropDown` (not `gtk::ComboBoxText`, which is a GTK 3 carry-over and
  deprecated in GTK 4).
- Use `adw::Banner` for persistent alerts such as the non-localhost endpoint warning.
  Call `set_revealed(false)` to hide it — a `gtk::Label` with an empty string still
  occupies vertical space.
- Place action buttons in a `gtk::ActionBar` passed to
  `AdwToolbarView::add_bottom_bar()`, not in a plain `gtk::Box` appended to the content
  area. For a focused utility window like the rewrite popup, actions belong at the bottom,
  not in the header bar.
- The `suggested-action` CSS class should follow workflow state: mark the next natural
  action, not the first button constructed. Remove it from buttons that represent a
  completed step.
- Apply the `dim-label` CSS class only to confirmatory or idle status text such as
  "Ready — …". Never dim instruction text or error messages.
- Use `adw::Clamp` (maximum_size 600) around content in utility windows to prevent
  edge-to-edge stretching at wider window sizes.
- Use the `card` Adwaita CSS class to visually distinguish read-only output panels from
  editable input areas.
- Use `preferences-system-symbolic` for settings access buttons. `emblem-system-symbolic`
  is an emblem icon for file overlays, not a UI control.

## Current Product Boundaries

For the current MVP, prefer:

- Ollama only
- GNOME custom shortcut or manual CLI invocation
- copy-back-to-clipboard only
- strict JSON parsing with clear failure messages

Defer unless explicitly requested:

- `llama.cpp`
- portal-based global shortcuts
- shell extensions
- D-Bus APIs
- packaging work beyond basic documentation

## Testing Expectations

Add or maintain focused tests for:

- prompt generation
- JSON parsing
- config validation
- CLI parsing
- small client-level helpers

Avoid over-investing in fragile desktop UI automation unless the user asks for it.

Before finishing substantial code changes, prefer running:

```bash
cargo fmt
cargo clippy --all-targets -- -D warnings
cargo test
```

## Documentation Expectations

When behavior changes in a user-visible way, update `README.md`.

When project guidance for future agents changes, update this file.

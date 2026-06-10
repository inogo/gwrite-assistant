# Single-instance rewrite selection — design notes

Status: **partially implemented, focus-on-reuse not solved for typical GNOME shortcuts**  
Branch: `gjs-port` (as of 2026-06)  
Related files: `src/app.js`, `src/application.js`, `src/activationToken.js`, `src/ui/popup.js`, `data/io.github.inogo.GwriteAssistant.desktop`

This document records the intended feature, what was built, experiments, failures, and recommended next steps. Read this before resuming work on second-launch behaviour or window focus.

---

## 1. Feature goal

When the user triggers rewrite mode while the app is already running:

```bash
gwrite-assistant --rewrite-selection
```

(or the desktop action / keyboard shortcut equivalent)

**Desired behaviour:**

1. Do **not** spawn a second long-lived process — reuse the existing `GApplication` instance (GTK default single-instance per `application_id`).
2. If a rewrite popup is already open, **focus** it and **reload** text from the primary selection / clipboard, then run rewrite again.
3. If no rewrite popup exists, open one as on cold start.
4. Plain `gwrite-assistant` (no args) should keep current behaviour: open settings; **no** settings-window reuse (explicit product choice).

**Out of scope (by decision):**

- Reusing / focusing an existing settings window on second `gwrite-assistant` launch.

---

## 2. Architecture before this work

- `parseEnv()` read `ARGV` once at startup.
- `Adw.Application` + `activate` handler routed to settings or popup based on fixed `startupMode`.
- `runAsync([])` — empty argv; GApplication never saw CLI.
- Second launch: D-Bus forwarded `activate` only; **flag lost**; primary still used first launch mode.
- `popup.present()` always created a new window.

---

## 3. What was implemented

### 3.1 Command-line routing (`src/app.js`)

- `Gio.ApplicationFlags.HANDLES_COMMAND_LINE` — every launch handled via `command-line` signal on the primary instance.
- `Gio.ApplicationFlags.SEND_ENVIRONMENT` — forward secondary process environment in `platform_data`.
- `runAsync(ARGV)` — argv passed to GApplication.
- Parse with existing `parseArgs()` on each invocation.
- `--rewrite-selection` → `popup.presentOrReload(app, sharedConfig, commandLine)`.
- No args → `settings.present()` (unchanged).

### 3.2 Rewrite window reuse (`src/ui/popup.js`)

- Module-level `rewriteWindow` / `rewriteController`, cleared on `destroy`.
- `presentOrReload()`:
  - Existing window → `presentWithActivation()` + `reloadFromSelection()`.
  - No window → `createRewriteWindow()` (same UI as before).
- `reloadFromSelection()` — extracted from one-shot initial load; increments `loadGeneration` to ignore stale in-flight HTTP.
- Cold start still uses one-shot `notify::is-active` before first clipboard read (Wayland focus timing).

### 3.3 Activation token plumbing (incomplete for real shortcuts)

- `src/activationToken.js` — reads `XDG_ACTIVATION_TOKEN` / `DESKTOP_STARTUP_ID` **before** GTK init (`main.js` imports it first).
- `src/application.js` — `GwriteApplication` subclass overrides `vfunc_add_platform_data()` to forward tokens from secondary → primary over D-Bus.
- `presentWithActivation()` — reads token from `platform_data` / `environ` / `commandLine.getenv()`, then `window.set_startup_id(token)` before `window.present()`.
- Debug logging with `GWRITE_LOG=debug`.

### 3.4 Desktop file (unchanged structure)

`data/io.github.inogo.GwriteAssistant.desktop` defines:

```ini
Actions=RewriteSelection;

[Desktop Action RewriteSelection]
Name=Rewrite selection
Exec=gwrite-assistant --rewrite-selection
```

`StartupNotify=true` on main entry.

---

## 4. Launch behaviour matrix

| Launch | First instance | Second launch (instance running) |
|--------|----------------|----------------------------------|
| `gwrite-assistant` | Settings window | Another settings window (no reuse) |
| `gwrite-assistant --rewrite-selection` | Rewrite popup | Reuse popup + reload (if window still open) |
| Second launch while popup closed | — | New popup (expected) |

**Single-instance:** one process per `io.github.inogo.GwriteAssistant` unless changed (see §8).

---

## 5. Wayland / GNOME focus model (why this is hard)

On Wayland, **focus stealing prevention** is enforced by the compositor (Mutter). An app cannot arbitrarily raise its window. It needs an **XDG activation token** proving the user just asked for that window (shortcut, launcher click, etc.).

Flow when it works:

1. GNOME Shell generates a token when launching an app.
2. Token travels via `XDG_ACTIVATION_TOKEN` env and/or D-Bus `platform_data` keys `activation-token` / `desktop-startup-id`.
3. Primary instance calls `gtk_window_set_startup_id()` / `window.set_startup_id()` **before** `present()`.
4. Compositor allows focus transfer.

When token is missing, `present()` may only trigger a **“application is ready”** notification — window stays behind other apps.

References:

- [XDG activation protocol](https://wayland.app/protocols/xdg-activation-v1)
- [Supporting Wayland XDG activation with Gtk/Glib](https://palant.info/2026/02/03/supporting-waylands-xdg-activation-protocol-with-gtk/glib/)
- GtkApplication adds startup data in `add_platform_data()` (see `gtk/gtkapplication.c` in GNOME gtk).

---

## 6. Experiments and results

### 6.1 Baseline: `HANDLES_COMMAND_LINE` + reuse

**Result:** Second launch reaches primary; clipboard reload works; **window does not come to front** — user sees GNOME notification only.

### 6.2 `GdkAppLaunchContext.setenv(DESKTOP_STARTUP_ID, …)`

**Result:** Wrong API for this job — `setenv` on launch context affects **child** processes, not the running app's window. Also triggered GJS warning: `setenv` expects 2 args, not 3.

### 6.3 `commandLine.get_environ()` iteration

**Result:** `get_environ()` is **null** on remote (forwarded) command lines → crash until null-checked.

### 6.4 `platformData.contains()`

**Result:** `get_platform_data()` returns `GLib.Variant` dict, not `GVariantDict` — use `lookup_value(key, null)` and `.unpack()`.

### 6.5 `commandLine.print()` in GJS

**Result:** Not available — use `commandLine.print_literal()`.

### 6.6 `window.set_startup_id()` + token from `platform_data`

**Result:** Correct API, but only helps when token is actually present.

### 6.7 Deferred `present()` via `GLib.idle_add` on remote activations

**Result:** Tried to fix race with reload; reverted to synchronous `present()` in handler (matches Gtk docs / sample patterns).

### 6.8 Early capture of `XDG_ACTIVATION_TOKEN` (`activationToken.js`)

**Reason:** GTK/Adw may read and unset token during init before secondary forwards it.

### 6.9 `GwriteApplication.vfunc_add_platform_data()`

**Result:** Forwards token when secondary has it. Hit `GLib.VariantParseError` due to malformed parse string (missing `>` and `}`) — fixed by building one dict entry per key with string concat:

```javascript
'{\'' + key + '\': <\'' + safeToken + '\'>}'
```

### 6.10 Debug log outcomes

| Scenario | Primary log (`GWRITE_LOG=debug`) | Focus |
|----------|----------------------------------|-------|
| Second launch from terminal (no env) | `token=no, remote=true, platform_data keys=cwd, environ, options` | No |
| Second launch with `XDG_ACTIVATION_TOKEN=test-token` | `token=yes, remote=true` | Works (when parse bug fixed) |
| GNOME custom shortcut: `gwrite-assistant --rewrite-selection` | `token=no, remote=true, platform_data keys=cwd, environ, options` | No (notification only) |
| `gtk-launch io.github.inogo.GwriteAssistant` | Token path works (Shell-mediated launch) | Yes |
| `gapplication action io.github.inogo.GwriteAssistant RewriteSelection` | Intended Shell-mediated action path | Yes (when app registered on D-Bus) |

**Key finding:** Plain custom shortcuts that exec `gwrite-assistant --rewrite-selection` often **do not** pass an activation token to the secondary process. Reuse + `set_startup_id` cannot fix focus without a token.

### 6.11 `gtk-launch` and `--rewrite-selection`

`gtk-launch APPLICATION [URI…]` only runs main `Exec=` line. Extra args are **file URIs**, not CLI flags.

**Workarounds that do pass tokens:**

```bash
# Main app (settings)
gtk-launch io.github.inogo.GwriteAssistant

# Rewrite via desktop action (preferred for shortcuts)
gapplication action io.github.inogo.GwriteAssistant RewriteSelection

# Or separate .desktop with Exec=gwrite-assistant --rewrite-selection
gtk-launch io.github.inogo.GwriteAssistant.rewrite
```

`gapplication list-actions io.github.inogo.GwriteAssistant` → `RewriteSelection` (when desktop file installed).

---

## 7. What works today vs what does not

### Works

- Single-instance forwarding of `--rewrite-selection` to primary.
- Reuse of open rewrite window + clipboard reload + rewrite.
- `loadGeneration` guard against stale HTTP after rapid re-triggers.
- Settings mode unchanged.
- All unit tests pass (`meson test -C _build`).
- Focus when activation token is present (simulated via `XDG_ACTIVATION_TOKEN` or Shell-mediated launch).

### Does not work (product gap)

- **Typical GNOME keyboard shortcut** bound to `gwrite-assistant --rewrite-selection` — reuse happens but **window stays unfocused**; user sees “Rewrite Selection is ready” notification.
- README still documents shortcut as bare command — should document `gapplication action` or separate desktop file.

---

## 8. Future plans and alternatives

Prioritised by simplicity for a small utility app.

### Option A — Document the “GNOME way” (minimal code)

- README: custom shortcut = `gapplication action io.github.inogo.GwriteAssistant RewriteSelection`.
- Optionally remove or slim activation-token forwarding code if shortcuts use this exclusively.
- Keep current single-instance + reuse implementation.

**Pros:** No compositor fight; matches `.desktop` `Actions=` design.  
**Cons:** Users must use specific shortcut command; `gapplication action` requires D-Bus app registration (works when app running or activatable).

### Option B — `NON_UNIQUE` for rewrite mode (recommended code hack)

On `--rewrite-selection` only, allow a **new process** each time (do not forward to primary):

- Each process gets its own `XDG_ACTIVATION_TOKEN` from Shell at launch.
- Drop reuse logic for rewrite path (or keep close-and-reopen per launch).
- Settings stay single-instance.

**Pros:** Plain shortcut `gwrite-assistant --rewrite-selection` may focus correctly.  
**Cons:** Multiple processes possible; slightly more RAM; need clean quit when idle.

### Option C — Close-and-reopen instead of reuse

On second rewrite while popup open: close window, create new one, `present()`.

**Pros:** Simpler code than reuse + generation guards.  
**Cons:** **Does not solve focus without token** — same Wayland restriction. Still useful as simplification combined with B.

### Option D — Second `.desktop` for `gtk-launch`

Install `io.github.inogo.GwriteAssistant.rewrite.desktop` with `Exec=gwrite-assistant --rewrite-selection`, shortcut:

```bash
gtk-launch io.github.inogo.GwriteAssistant.rewrite
```

**Pros:** `StartupNotify=true` + Shell launch context.  
**Cons:** Extra installed file; still single-instance forwarding unless combined with B.

### Option E — Full GtkApplication / activation polish

- Subclass `Gtk.Application` instead of `Adw.Application` if needed for more startup hooks.
- Implement `vfunc_local_command_line` (only if debugging forwarding).
- Wire `activate_action` for desktop `RewriteSelection` explicitly.
- Investigate `gapplication action` when app not yet running (D-Bus activation).

**Pros:** “Correct” long-term GNOME integration.  
**Cons:** High complexity for MVP; may still require users to avoid raw exec shortcuts.

### Option F — Accept notification-only on reuse

Keep reuse; document that user Alt-Tabs to window. Not great UX.

---

## 9. Recommended direction when resuming

1. **Short term:** Update README with `gapplication action … RewriteSelection` as the supported hotkey command; verify on target GNOME version.
2. **Medium term:** Implement **Option B** (`NON_UNIQUE` for rewrite-only launches) and **delete or drastically simplify** token forwarding (`application.js`, `activationToken.js`, `presentWithActivation` complexity).
3. **If keeping single-instance reuse:** Only invest in focus fixes when launch path guarantees a token (Options A or D).

Suggested acceptance criteria for “done”:

- [ ] User presses configured shortcut → rewrite popup visible and focused (or foregrounded) within one action.
- [ ] Second press while popup open → new selection loaded (reuse or new window — product choice).
- [ ] No JS errors on second launch.
- [ ] Documented shortcut command in README.

---

## 10. Debugging checklist

```bash
# Run from source with debug logs
GWRITE_LOG=debug GSETTINGS_SCHEMA_DIR=_build/data gjs -m src/main.js -- --rewrite-selection

# Simulate token on second terminal launch
GWRITE_LOG=debug XDG_ACTIVATION_TOKEN=test-token GSETTINGS_SCHEMA_DIR=_build/data gjs -m src/main.js -- --rewrite-selection

# List desktop actions
gapplication list-actions io.github.inogo.GwriteAssistant

# Shell-mediated rewrite action
gapplication action io.github.inogo.GwriteAssistant RewriteSelection
```

Look for:

- `Window activation: token=yes|no, remote=true`
- `platform_data keys=…` and `environ_type=…`

---

## 11. Code map (current)

```
src/main.js              → imports activationToken.js first, then run()
src/activationToken.js   → early env capture
src/application.js       → GwriteApplication + vfunc_add_platform_data
src/app.js               → command-line handler, GwriteApplication
src/ui/popup.js          → presentOrReload, reloadFromSelection, presentWithActivation
data/*.desktop           → RewriteSelection action
```

To remove activation experiment later, likely delete `activationToken.js`, revert `application.js` to plain `Adw.Application`, simplify `presentWithActivation` to `window.present()`.

---

## 12. Related reading

- [Gio.Application command-line signal](https://docs.gtk.org/gio/signal.Application.command-line.html)
- [Gtk.Window.set_startup_id](https://docs.gtk.org/gtk4/method.Window.set_startup_id.html)
- [GNOME GApplication D-Bus API (platform data keys)](https://wiki.gnome.org/Projects/GLib/GApplication/DBusAPI) (archive)
- Project `AGENTS.md` — clipboard read on `notify::is-active`, not `map`

---

## 13. Changelog (this effort)

| Date | Change |
|------|--------|
| 2026-06 | Initial single-instance + `HANDLES_COMMAND_LINE` |
| 2026-06 | `presentOrReload`, `loadGeneration`, window tracking |
| 2026-06 | Activation token forwarding attempts; multiple GJS API fixes |
| 2026-06 | Identified shortcut-without-token as root cause of focus failure |
| 2026-06 | Documented `gapplication action` / `gtk-launch` alternatives |

**Status:** Feature functionally works (reuse + reload); **focus on second launch via typical custom shortcut remains unresolved** pending product decision (§8).

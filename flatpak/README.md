# Flatpak (local install)

These files let you build and install Gwrite Assistant as a user Flatpak on your
machines, without publishing to Flathub.

## Install host tools

Building a Flatpak needs two programs on the **build machine**. `flatpak` installs and
runs apps; `flatpak-builder` compiles your manifest. Most distros ship them separately.

**Fedora:**

```bash
sudo dnf install flatpak flatpak-builder
```

**Ubuntu / Debian:**

```bash
sudo apt install flatpak flatpak-builder
```

**Arch Linux:**

```bash
sudo pacman -S flatpak flatpak-builder
```

Add Flathub (once per user or system) if it is not already configured:

```bash
flatpak remote-add --if-not-exists flathub https://flathub.org/repo/flathub.flatpakrepo
```

Check that both commands exist:

```bash
flatpak --version
flatpak-builder --version
```

If `flatpak-builder: command not found`, install the `flatpak-builder` package above —
installing `flatpak` alone is not enough.

## Prerequisites (runtimes)

Install the GNOME 50 runtime, SDK, and Rust extension:

```bash
flatpak install flathub org.gnome.Platform//50 org.gnome.Sdk//50 org.freedesktop.Sdk.Extension.rust-stable//25.08
```

The Rust extension branch (`25.08`) must match the Freedesktop SDK version used by
`org.gnome.Platform//50`. If install fails, run:

```bash
flatpak remote-info flathub org.gnome.Sdk//50
```

and pick the `org.freedesktop.Sdk.Extension.rust-stable` branch shown for that runtime.

## Build and install (same machine)

From the **repository root**:

```bash
make flatpak
# or: flatpak-builder --user --install --force-clean flatpak/builddir flatpak/io.github.inogo.GwriteAssistant.yml
```

The first build downloads Rust crates from the internet during the compile step. The
manifest enables `--share=network` for the **build** sandbox (separate from the app's
runtime `finish-args`). Later builds reuse the cache unless you pass `--force-clean`.

### Build fails with exit code 101 / `Could not resolve host: index.crates.io`

`flatpak-builder` runs `cargo` in an offline sandbox by default. Without network access,
the first build cannot fetch crates and fails with errors like:

```text
error: failed to get `libadwaita` as a dependency ...
Caused by: [6] Could not resolve hostname (Could not resolve host: index.crates.io)
```

The manifest already adds `build-args: [--share=network]` on the `gwrite-assistant`
module. If you still see this error, check that your machine has working DNS/internet
while building. For fully offline or reproducible builds, use vendored sources instead
(see below).

Run the app:

```bash
make flatpak-run
flatpak run io.github.inogo.GwriteAssistant --rewrite-selection
```

Config is stored inside the sandbox at:

`~/.var/app/io.github.inogo.GwriteAssistant/config/gwriteassistant/config.toml`

## Copy to another computer (offline bundle)

On the build machine:

```bash
make flatpak-bundle
# or:
# flatpak-builder --repo=flatpak/repo --force-clean flatpak/builddir flatpak/io.github.inogo.GwriteAssistant.yml
# flatpak build-bundle flatpak/repo gwrite-assistant.flatpak io.github.inogo.GwriteAssistant
```

Copy `gwrite-assistant.flatpak` to the other machine. That machine only needs
`flatpak` (not `flatpak-builder`). Install the same runtime first (see Prerequisites),
then:

```bash
flatpak install --user gwrite-assistant.flatpak
```

## Ollama on the host

A Flatpak sandbox does **not** reach `127.0.0.1` on the host the same way a native
app does. If rewrite fails to connect to local Ollama:

1. Configure Ollama to listen on all interfaces, e.g. `OLLAMA_HOST=0.0.0.0:11434`, and
   in Gwrite Assistant settings set the server address to your host IP
   (e.g. `http://192.168.1.10:11434`), or
2. Use a remote OpenAI-compatible endpoint instead.

Remote HTTPS APIs work with the default `finish-args` (`--share=network`).

## Optional: offline/reproducible Rust deps

For builds without network access during `flatpak-builder`, generate a vendored
source list from `Cargo.lock` using
[flatpak-builder-tools](https://github.com/flatpak/flatpak-builder-tools/tree/master/cargo),
add `cargo-sources.json` to the module `sources`, and set `CARGO_NET_OFFLINE=true` in
`build-options.env`. The default manifest uses online `cargo build` for simplicity.

## Clean up

Remove the installed app:

```bash
flatpak uninstall --user io.github.inogo.GwriteAssistant
```

Add `--delete-data` to also remove sandbox settings under
`~/.var/app/io.github.inogo.GwriteAssistant`.

Remove local build leftovers from the repository root:

```bash
make clean
# or: rm -rf flatpak/builddir flatpak/repo gwrite-assistant.flatpak
```

A native install in `~/.local` is separate. Uninstall that with the commands in the
main [README.md](../README.md). If both are present, the native copy can hide the
Flatpak from the app menu and from the `gwrite-assistant` command.

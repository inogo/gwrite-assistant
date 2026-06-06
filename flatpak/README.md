# Flatpak (local install)

Build and install Gwrite Assistant as a user Flatpak.

## Host tools

**Fedora:**

```bash
sudo dnf install flatpak flatpak-builder
```

**Ubuntu / Debian:**

```bash
sudo apt install flatpak flatpak-builder
```

Add Flathub if needed:

```bash
flatpak remote-add --if-not-exists flathub https://flathub.org/repo/flathub.flatpakrepo
```

## Runtimes

```bash
flatpak install flathub org.gnome.Platform//50 org.gnome.Sdk//50
```

## Build and install

From the **repository root**:

```bash
flatpak-builder --user --install --force-clean flatpak/builddir flatpak/io.github.inogo.GwriteAssistant.yml
```

Run the app:

```bash
flatpak run io.github.inogo.GwriteAssistant
flatpak run io.github.inogo.GwriteAssistant --rewrite-selection
```

## Config location

GSettings keys are stored inside the sandbox at:

`~/.var/app/io.github.inogo.GwriteAssistant/config/glib-2.0/settings/`

## Ollama on the host

A Flatpak sandbox does not reach `127.0.0.1` on the host the same way a native app does.
If rewrite fails to connect to local Ollama:

1. Configure Ollama to listen on all interfaces, e.g. `OLLAMA_HOST=0.0.0.0:11434`, and
   set the server address in settings to your host IP (e.g. `http://192.168.1.10:11434`), or
2. Use a remote OpenAI-compatible endpoint instead.

## Bundle for another machine

```bash
flatpak-builder --repo=flatpak/repo --force-clean flatpak/builddir flatpak/io.github.inogo.GwriteAssistant.yml
flatpak build-bundle flatpak/repo gwrite-assistant.flatpak io.github.inogo.GwriteAssistant
```

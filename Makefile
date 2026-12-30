# Gwrite Assistant — build, install, and release helpers.
# Run `make help` for the list of targets.

APP_ID      := io.github.inogo.GwriteAssistant
BIN_NAME    := gwrite-assistant
PREFIX      ?= $(HOME)/.local
TARGET_DIR  := $(or $(CARGO_TARGET_DIR),target)
VERSION     := $(shell sed -n 's/^version = "\(.*\)"/\1/p' Cargo.toml | head -n1)
ICON_SIZES  := 16 32 48 64 128 256 512
FLATPAK_MANIFEST := flatpak/$(APP_ID).yml
FLATPAK_BUILDDIR := flatpak/builddir
FLATPAK_REPO     := flatpak/repo
FLATPAK_BUNDLE   := $(BIN_NAME).flatpak

.PHONY: help all build release run rewrite test fmt clippy check \
	install uninstall flatpak flatpak-run flatpak-bundle \
	version changelog bump clean

help:
	@echo "Gwrite Assistant $(VERSION)"
	@echo
	@echo "Development:"
	@echo "  make build          Debug build"
	@echo "  make release        Release build"
	@echo "  make run            Open the settings window"
	@echo "  make rewrite        Open the rewrite-selection popup"
	@echo "  make check          Format check, clippy, and tests"
	@echo "  make test           Run unit tests"
	@echo
	@echo "Install:"
	@echo "  make install        Install a release build into $(PREFIX)"
	@echo "  make uninstall      Remove the native install from $(PREFIX)"
	@echo "  make flatpak        Build and install a user Flatpak"
	@echo "  make flatpak-run    Run the installed Flatpak"
	@echo "  make flatpak-bundle Build $(FLATPAK_BUNDLE) for another machine"
	@echo
	@echo "Release:"
	@echo "  make version        Print the current version"
	@echo "  make changelog      Show CHANGELOG.md"
	@echo "  make bump NEW_VERSION=x.y.z"
	@echo "                      Stamp Cargo.toml, CHANGELOG.md, and AppStream metadata"
	@echo "  make clean          Remove local build leftovers"

all: build

build:
	cargo build

release:
	cargo build --release

run:
	cargo run

rewrite:
	cargo run -- --rewrite-selection

test:
	cargo test

fmt:
	cargo fmt

clippy:
	cargo clippy --all-targets -- -D warnings

check:
	cargo fmt --check
	cargo clippy --all-targets -- -D warnings
	cargo test

install: release
	install -Dm755 $(TARGET_DIR)/release/$(BIN_NAME) $(PREFIX)/bin/$(BIN_NAME)
	install -Dm644 data/$(APP_ID).desktop \
		$(PREFIX)/share/applications/$(APP_ID).desktop
	install -Dm644 data/$(APP_ID).metainfo.xml \
		$(PREFIX)/share/metainfo/$(APP_ID).metainfo.xml
	@for size in $(ICON_SIZES); do \
		install -Dm644 data/icons/hicolor/$${size}x$${size}/apps/$(APP_ID).png \
			$(PREFIX)/share/icons/hicolor/$${size}x$${size}/apps/$(APP_ID).png; \
	done
	-update-desktop-database $(PREFIX)/share/applications
	-gtk-update-icon-cache -f $(PREFIX)/share/icons/hicolor
	@echo "Installed $(BIN_NAME) $(VERSION) into $(PREFIX)"

uninstall:
	rm -f $(PREFIX)/bin/$(BIN_NAME)
	rm -f $(PREFIX)/share/applications/$(APP_ID).desktop
	rm -f $(PREFIX)/share/metainfo/$(APP_ID).metainfo.xml
	rm -f $(PREFIX)/share/icons/hicolor/*/apps/$(APP_ID).png
	-update-desktop-database $(PREFIX)/share/applications
	-gtk-update-icon-cache -f $(PREFIX)/share/icons/hicolor
	@echo "Removed native install from $(PREFIX)"

flatpak:
	flatpak-builder --user --install --force-clean $(FLATPAK_BUILDDIR) $(FLATPAK_MANIFEST)

flatpak-run:
	flatpak run $(APP_ID)

flatpak-bundle:
	flatpak-builder --repo=$(FLATPAK_REPO) --force-clean $(FLATPAK_BUILDDIR) $(FLATPAK_MANIFEST)
	flatpak build-bundle $(FLATPAK_REPO) $(FLATPAK_BUNDLE) $(APP_ID)
	@echo "Wrote $(FLATPAK_BUNDLE)"

version:
	@echo $(VERSION)

changelog:
	@cat CHANGELOG.md

bump:
ifndef NEW_VERSION
	$(error Usage: make bump NEW_VERSION=x.y.z)
endif
	python3 scripts/bump-version.py $(NEW_VERSION)

clean:
	cargo clean
	rm -rf $(FLATPAK_BUILDDIR) $(FLATPAK_REPO) $(FLATPAK_BUNDLE)

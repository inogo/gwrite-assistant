#!/usr/bin/env python3
"""Stamp a new app version across Cargo.toml, CHANGELOG.md, and AppStream metadata."""

from __future__ import annotations

import argparse
import datetime as dt
import re
import subprocess
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
CARGO_TOML = ROOT / "Cargo.toml"
CHANGELOG = ROOT / "CHANGELOG.md"
METAINFO = ROOT / "data" / "io.github.inogo.GwriteAssistant.metainfo.xml"
VERSION_RE = re.compile(r"^[0-9]+\.[0-9]+\.[0-9]+(?:[-.][0-9A-Za-z.-]+)?$")
UNRELEASED_HEADING = "## [Unreleased]"
COMPARE_LINK_RE = re.compile(r"^\[Unreleased\]: .+$", re.MULTILINE)


def current_version() -> str:
    in_package = False
    for line in CARGO_TOML.read_text(encoding="utf-8").splitlines():
        stripped = line.strip()
        if stripped == "[package]":
            in_package = True
            continue
        if in_package and stripped.startswith("["):
            break
        if in_package and stripped.startswith("version"):
            match = re.search(r'version\s*=\s*"([^"]+)"', stripped)
            if match:
                return match.group(1)
    raise SystemExit("Could not read package.version from Cargo.toml")


def write_cargo_version(new_version: str) -> None:
    lines = CARGO_TOML.read_text(encoding="utf-8").splitlines(keepends=True)
    in_package = False
    replaced = False
    out: list[str] = []
    for line in lines:
        stripped = line.strip()
        if stripped == "[package]":
            in_package = True
        elif in_package and stripped.startswith("["):
            in_package = False
        if in_package and stripped.startswith("version") and not replaced:
            newline = "\n" if line.endswith("\n") else ""
            out.append(f'version = "{new_version}"{newline}')
            replaced = True
            continue
        out.append(line)
    if not replaced:
        raise SystemExit("Could not update package.version in Cargo.toml")
    CARGO_TOML.write_text("".join(out), encoding="utf-8")


def changelog_unreleased_body(text: str) -> str:
    start = text.find(UNRELEASED_HEADING)
    if start < 0:
        raise SystemExit("CHANGELOG.md is missing a ## [Unreleased] heading")
    body_start = start + len(UNRELEASED_HEADING)
    next_heading = re.search(r"^## \[", text[body_start:], re.MULTILINE)
    body_end = body_start + next_heading.start() if next_heading else len(text)
    return text[body_start:body_end].strip("\n")


def stamp_changelog(new_version: str, date: str) -> str:
    text = CHANGELOG.read_text(encoding="utf-8")
    notes = changelog_unreleased_body(text)
    start = text.find(UNRELEASED_HEADING)
    body_start = start + len(UNRELEASED_HEADING)
    next_heading = re.search(r"^## \[", text[body_start:], re.MULTILINE)
    body_end = body_start + next_heading.start() if next_heading else len(text)

    stamped = f"{UNRELEASED_HEADING}\n\n## [{new_version}] - {date}\n"
    if notes:
        stamped += f"\n{notes}\n"
    stamped += "\n"

    updated = text[:start] + stamped + text[body_end:].lstrip("\n")
    repo = "https://github.com/inogo/gwrite-assistant"
    unreleased_link = f"[Unreleased]: {repo}/compare/v{new_version}...HEAD"
    version_link = f"[{new_version}]: {repo}/releases/tag/v{new_version}"

    if COMPARE_LINK_RE.search(updated):
        updated = COMPARE_LINK_RE.sub(unreleased_link, updated, count=1)
        if not re.search(rf"^\[{re.escape(new_version)}\]: ", updated, re.MULTILINE):
            updated = updated.rstrip() + f"\n{version_link}\n"
    else:
        updated = updated.rstrip() + f"\n\n{unreleased_link}\n{version_link}\n"

    if not updated.endswith("\n"):
        updated += "\n"
    CHANGELOG.write_text(updated, encoding="utf-8")
    return notes


def xml_escape(text: str) -> str:
    return (
        text.replace("&", "&amp;")
        .replace("<", "&lt;")
        .replace(">", "&gt;")
        .replace('"', "&quot;")
    )


def notes_to_metainfo_description(notes: str) -> str:
    bullets: list[str] = []
    paragraphs: list[str] = []
    for raw in notes.splitlines():
        line = raw.strip()
        if not line or line.startswith("#"):
            continue
        if line.startswith("- "):
            bullets.append(xml_escape(line[2:].strip()))
        else:
            paragraphs.append(xml_escape(line))

    parts = ["      <description>"]
    for paragraph in paragraphs:
        parts.append(f"        <p>{paragraph}</p>")
    if bullets:
        parts.append("        <ul>")
        for bullet in bullets:
            parts.append(f"          <li>{bullet}</li>")
        parts.append("        </ul>")
    if not paragraphs and not bullets:
        parts.append("        <p>See CHANGELOG.md for details.</p>")
    parts.append("      </description>")
    return "\n".join(parts)


def stamp_metainfo(new_version: str, date: str, notes: str) -> None:
    text = METAINFO.read_text(encoding="utf-8")
    if re.search(rf'<release version="{re.escape(new_version)}"', text):
        raise SystemExit(f"metainfo already has a release for {new_version}")

    release = (
        f'    <release version="{new_version}" date="{date}">\n'
        f"{notes_to_metainfo_description(notes)}\n"
        f"    </release>\n"
    )

    if "<releases>" in text:
        updated = text.replace("<releases>\n", f"<releases>\n{release}", 1)
    elif "</component>" in text:
        block = f"  <releases>\n{release}  </releases>\n"
        updated = text.replace("</component>", f"{block}</component>", 1)
    else:
        raise SystemExit("Could not find </component> in metainfo XML")

    METAINFO.write_text(updated, encoding="utf-8")


def refresh_lockfile() -> None:
    subprocess.run(
        ["cargo", "metadata", "--format-version=1", "--no-deps", "--offline"],
        cwd=ROOT,
        check=True,
        stdout=subprocess.DEVNULL,
    )


def parse_args() -> argparse.Namespace:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("new_version", help="New version, for example 0.2.0")
    parser.add_argument(
        "--date",
        default=dt.date.today().isoformat(),
        help="Release date (YYYY-MM-DD). Defaults to today.",
    )
    return parser.parse_args()


def main() -> int:
    args = parse_args()
    new_version = args.new_version.strip()
    if not VERSION_RE.match(new_version):
        raise SystemExit(f"Invalid version: {new_version}")

    old_version = current_version()
    if new_version == old_version:
        raise SystemExit(f"Version is already {old_version}")

    write_cargo_version(new_version)
    notes = stamp_changelog(new_version, args.date)
    stamp_metainfo(new_version, args.date, notes)
    refresh_lockfile()

    print(f"Bumped {old_version} → {new_version}")
    print("Updated Cargo.toml, Cargo.lock, CHANGELOG.md, and AppStream metadata.")
    if not notes.strip():
        print("Note: Unreleased had no notes. Add them in CHANGELOG.md if needed.")
    return 0


if __name__ == "__main__":
    sys.exit(main())

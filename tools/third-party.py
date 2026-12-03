#!/usr/bin/env python3
"""Refresh the direct dependency inventory from Cargo's locked workspace graph."""
import argparse
import json
from pathlib import Path
import subprocess

ROOT = Path(__file__).resolve().parents[1]
START = "<!-- BEGIN cargo inventory -->"
END = "<!-- END cargo inventory -->"


def inventory():
    graph = json.loads(subprocess.check_output(
        ["cargo", "metadata", "--locked", "--format-version", "1"], cwd=ROOT,
    ))
    workspace = set(graph["workspace_members"])
    direct = {
        dep["pkg"]
        for node in graph["resolve"]["nodes"] if node["id"] in workspace
        for dep in node["deps"]
        if any(kind["kind"] != "dev" for kind in dep["dep_kinds"])
    } - workspace
    packages = sorted(
        (p for p in graph["packages"] if p["id"] in direct),
        key=lambda p: (p["name"], p["version"]),
    )
    lines = ["| Package | Locked version | Manifest license |", "| --- | --- | --- |"]
    for package in packages:
        license_name = package["license"] or "See upstream notices"
        lines.append(f'| {package["name"]} | {package["version"]} | {license_name} |')
    return "\n".join(lines)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--check", action="store_true")
    args = parser.parse_args()
    path = ROOT / "THIRD_PARTY.md"
    original = path.read_text(encoding="utf-8")
    before, section = original.split(START)
    _, after = section.split(END)
    updated = before + START + "\n" + inventory() + "\n" + END + after
    if updated != original:
        if args.check:
            raise SystemExit("Dependency inventory is stale. Run python3 tools/third-party.py")
        path.write_text(updated, encoding="utf-8")


if __name__ == "__main__":
    main()

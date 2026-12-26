#!/usr/bin/env python3
"""Verify the vendored prpr files against the pinned upstream Git blobs."""
import hashlib
import json
import subprocess
import tempfile
from pathlib import Path

root = Path(__file__).resolve().parents[1] / "vendor/phira"
manifest = json.loads((root / "UPSTREAM.json").read_text())
assert manifest["revision"] == "0afd16621dd66557841a8cffe6813afff63335ec"
# Verify the documented delta and still compare against the actual upstream
# bytes. Never replace the upstream digest with a patched-file digest.
patches = {
    "autoplay-fx-color.patch": ["prpr/src/judge.rs"],
    "noise-touch-filter.patch": ["prpr/src/judge.rs"],
    "zip-entry-names.patch": ["prpr/src/ext.rs", "prpr/src/fs.rs"],
    "speed-bezier.patch": ["prpr/src/parse/rpe.rs"],
}
# Autoplay shares one emission site for ordinary hits and Hold releases.
manual, autoplay = (root / "prpr/src/judge.rs").read_text().split("fn auto_play_update(")
perfect_hit = next(line.strip() for line in manual.splitlines()
                   if "res.emit_at_origin(" in line and "fx_perfect()" in line)
assert "note.fx_color" in perfect_hit and perfect_hit in autoplay, "Autoplay lost the per-note Perfect tint"

upstream_bytes = {}
with tempfile.TemporaryDirectory(prefix="phistudio-prpr-source-") as directory:
    restored = Path(directory)
    for patch, files in patches.items():
        for name in files:
            path = restored / name
            path.parent.mkdir(parents=True, exist_ok=True)
            # Several patches can touch the same upstream file.
            if not path.exists():
                path.write_bytes((root / name).read_bytes())
        subprocess.run(["git", "apply", "--reverse", str(root / "patches" / patch)],
                       cwd=restored, check=True)
        for name in files:
            upstream_bytes[name] = (restored / name).read_bytes()
for name, expected in manifest["files"].items():
    data = upstream_bytes[name] if name in upstream_bytes else (root / name).read_bytes()
    blob = b"blob " + str(len(data)).encode() + b"\0" + data
    assert hashlib.sha256(data).hexdigest() == expected["sha256"], name
    assert hashlib.sha1(blob).hexdigest() == expected["git_blob"], name
original = (root / "UPSTREAM-Cargo.toml").read_text()
a = original.index("members = [")
b = original.index("]", a) + 1
expected_workspace = original[:a] + 'members = ["prpr", "prpr-auto-offset", "prpr-l10n", "prpr-avc"]' + original[b:]
expected_workspace = expected_workspace.replace('zip = { version = "8.3.0"', 'zip = { version = "9.0.5"')
expected_workspace = expected_workspace.replace('lru = "0.16.3"', 'lru = "0.18.2"')
assert (root / "Cargo.toml").read_text() == expected_workspace
print(f'PASS: {len(manifest["files"])} verified upstream files with documented patches; prpr {manifest["revision"]}')

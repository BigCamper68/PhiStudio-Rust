"""Rebuild the two portable modules and optionally build the SDK examples."""
import argparse
import hashlib
import json
from pathlib import Path
import shutil
import subprocess
import tomllib

ROOT = Path(__file__).resolve().parents[1]
OUT = ROOT / "assets/plugin-catalog"
TARGET = ROOT / "target/catalog"
args = argparse.ArgumentParser(description=__doc__)
args.add_argument("--examples", action="store_true", help="Also refresh the Wasm examples")
args.add_argument("--check", action="store_true", help="Check packaged bytes without building")
options = args.parse_args()


def build(path, output):
    subprocess.run(["cargo", "build", "--release", "--locked", "--target",
                    "wasm32-unknown-unknown", "--manifest-path", str(path / "Cargo.toml"),
                    "--target-dir", str(TARGET)], cwd=ROOT, check=True)
    package = tomllib.loads((path / "Cargo.toml").read_text())["package"]
    binary = package["name"].replace("-", "_") + ".wasm"
    shutil.copyfile(TARGET / "wasm32-unknown-unknown/release" / binary, output)


packages = {"tools": ROOT / "plugins/studio-tools", "linter": ROOT / "plugins/chart-linter"}
if not options.check:
    for name, path in packages.items():
        build(path, OUT / (name + ".wasm"))
    if options.examples:
        for path in sorted((ROOT / "examples/plugins").iterdir()):
            if (path / "Cargo.toml").exists():
                build(path, path / "plugin.wasm")
catalog = json.loads((OUT / "index.json").read_text())
ids = [item["manifest"]["id"] for item in catalog] + ["phistudio.chart-linter"]
if len(set(ids)) != len(ids):
    raise SystemExit("Duplicate catalog ID")
files = [OUT / (name + ".wasm") for name in packages]
files.extend([OUT / "index.json", ROOT / "plugins/chart-linter/manifest.json"])
for package in [*packages.values(), ROOT / "crates/phistudio-sdk"]:
    files.extend(sorted((package / "src").rglob("*.rs")))
    files.append(package / "Cargo.toml")
    if (package / "Cargo.lock").exists():
        files.append(package / "Cargo.lock")
hashes = {str(f.relative_to(ROOT)): hashlib.sha256(f.read_bytes()).hexdigest() for f in files}
record = OUT / "SHA256.json"
if options.check:
    if hashes != json.loads(record.read_text()):
        raise SystemExit("Catalog inputs or binaries changed. Rebuild with tools/plugin-catalog.py")
else:
    record.write_text(json.dumps(hashes, indent=2, sort_keys=True) + "\n")
print(f"Verified {len(ids)} entries and {len(files)} catalog file hashes")

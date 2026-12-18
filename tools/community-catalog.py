"""Stage a reviewed, self-contained Wasm plugin. Never build the submitter's code."""
import argparse
import hashlib
import json
from pathlib import Path
import re
import subprocess
import tempfile
import urllib.request

ROOT = Path(__file__).resolve().parents[1]
CATALOG = ROOT / "catalog"
INDEX = CATALOG / "index.json"
MODULES = CATALOG / "modules"
CATEGORIES = ("Analysis", "Generation", "Maintenance", "Other")
MAX_MODULE = 16 * 1024 * 1024
MAX_INDEX = 4 * 1024 * 1024
MAX_README = 64 * 1024


class NoRedirect(urllib.request.HTTPRedirectHandler):
    def redirect_request(self, *args):
        return None


def require(condition, message):
    if not condition:
        raise SystemExit(message)


def source(repo, revision, directory):
    parts = repo.split("/")
    if directory:
        parts += directory.split("/")
    require(len(repo.split("/")) == 2 and all(
        re.fullmatch(r"[a-zA-Z0-9_.-]{1,100}", p) and p not in (".", "..") for p in parts
    ), "Expected owner/repository and a relative package directory")
    require(re.fullmatch(r"[0-9a-f]{40}", revision), "Pin a full lowercase commit SHA")
    return f"https://raw.githubusercontent.com/{repo}/{revision}/" + (directory + "/" if directory else "")


def fetch(base, name, limit):
    with urllib.request.build_opener(NoRedirect).open(base + name, timeout=30) as response:
        require(response.status == 200, "Expected HTTP 200")
        data = response.read(limit + 1)
    require(0 < len(data) <= limit, f"Invalid size for {name}")
    return data


def check_item(item, module):
    source(item["repository"], item["revision"], item["directory"])
    require(item["category"] in CATEGORIES, "Unknown category")
    require(item["readme"].strip() and len(item["readme"].encode()) <= MAX_README, "Invalid README")
    require(0 < len(module) <= MAX_MODULE, "Invalid module size")
    require(hashlib.sha256(module).hexdigest() == item["sha256"], "Module digest mismatch")
    manifest = item["manifest"]
    require(manifest["backend"] == {"kind": "wasm", "entry": "plugin.wasm"}, "Expected plugin.wasm")
    with tempfile.TemporaryDirectory() as tmp:
        package = Path(tmp)
        (package / "manifest.json").write_text(json.dumps(manifest), encoding="utf-8")
        (package / "plugin.wasm").write_bytes(module)
        subprocess.run(["cargo", "run", "--quiet", "--locked", "-p", "phistudio-plugins",
                        "--bin", "phistudio-plugin", "--", "validate", tmp], cwd=ROOT, check=True)


def check(index, pending=None):
    require(index["format"] == 1 and len(index["plugins"]) <= 256, "Invalid catalog")
    ids = {e["manifest"]["id"] for e in json.loads((ROOT / "assets/plugin-catalog/index.json").read_bytes())}
    ids.add(json.loads((ROOT / "plugins/chart-linter/manifest.json").read_bytes())["id"])
    for item in index["plugins"]:
        key = item["manifest"]["id"]
        require(key not in ids, f"Duplicate or bundled ID: {key}")
        ids.add(key)
        digest = item["sha256"]
        require(re.fullmatch(r"[0-9a-f]{64}", digest), "Invalid SHA-256")
        path = MODULES / (digest + ".wasm")
        require(not path.is_symlink(), "Invalid module path")
        module = pending if pending is not None and digest == hashlib.sha256(pending).hexdigest() else path.read_bytes()
        check_item(item, module)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    sub = parser.add_subparsers(dest="command", required=True)
    sub.add_parser("check")
    stage = sub.add_parser("stage")
    stage.add_argument("repository")
    stage.add_argument("revision")
    stage.add_argument("--category", choices=CATEGORIES, default="Other")
    stage.add_argument("--directory", default="")
    stage.add_argument("--module", type=Path, help="Local module rebuilt from reviewed source")
    sub.add_parser("remove").add_argument("id")
    args = parser.parse_args()
    require(INDEX.stat().st_size <= MAX_INDEX, "Catalog exceeds 4 MiB")
    index = json.loads(INDEX.read_bytes())
    plugins = index["plugins"]
    module = None
    if args.command == "stage":
        url = source(args.repository, args.revision, args.directory)
        manifest = json.loads(fetch(url, "manifest.json", 1024 * 1024))
        readme = fetch(url, "README.md", MAX_README).decode("utf-8-sig")
        module = args.module.read_bytes() if args.module else fetch(url, "plugin.wasm", MAX_MODULE)
        digest = hashlib.sha256(module).hexdigest()
        for old in plugins:
            if old["manifest"]["id"] == manifest["id"]:
                require(old["repository"].lower() == args.repository.lower(), "Plugin ID belongs to another repository")
                require(old["manifest"]["version"] != manifest["version"] or old["sha256"] == digest,
                        "Changed binaries need a new plugin version")
                plugins.remove(old)
                break
        plugins.append(dict(repository=args.repository, revision=args.revision, directory=args.directory,
                            category=args.category, sha256=digest, manifest=manifest, readme=readme))
        plugins.sort(key=lambda p: p["manifest"]["id"])
    elif args.command == "remove":
        index["plugins"] = [p for p in plugins if p["manifest"]["id"] != args.id]
        require(len(index["plugins"]) < len(plugins), "No such plugin")
    check(index, module)
    if args.command != "check":
        raw = (json.dumps(index, ensure_ascii=False, indent=2) + "\n").encode()
        require(len(raw) <= MAX_INDEX, "Catalog exceeds 4 MiB")
        if module is not None:
            MODULES.mkdir(exist_ok=True)
            (MODULES / (digest + ".wasm")).write_bytes(module)
        INDEX.write_bytes(raw)
    print(f"Validated {len(index['plugins'])} community entries")


if __name__ == "__main__":
    main()

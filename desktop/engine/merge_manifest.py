#!/usr/bin/env python3
"""Writes the results of repackage.py (dist/<platform>.json) into manifest.json."""
import json
import pathlib
import sys

HERE = pathlib.Path(__file__).resolve().parent
target = HERE / "manifest.json"
manifest = json.loads(target.read_text())
upstream = json.loads((HERE / "upstream.json").read_text())
if manifest["ollama_version"] != upstream["ollama_version"]:
    sys.exit("Update the macOS entry and ollama_version in manifest.json by hand first.")
for path in sorted(pathlib.Path(sys.argv[1]).rglob("*.json")):
    r = json.loads(path.read_text())
    manifest["assets"][r["platform"]] = r["asset"]
    if "nvidia" in r:
        manifest["nvidia_addons"][r["platform"]] = r["nvidia"]
target.write_text(json.dumps(manifest, indent=2) + "\n")
print(target.read_text())

#!/usr/bin/env bash
# Puts the AI engine where `tauri build --config src-tauri/tauri.engine.conf.json` packs it
# into the installer. Needs `gh` signed in to the repository.
#
#   desktop/engine/fetch_package.sh linux-x86_64
set -euo pipefail
here="$(cd "$(dirname "$0")" && pwd)"
out="$here/../src-tauri/engine-package"
field() { jq -r ".assets[\"$1\"].$2" "$here/manifest.json" | tr -d '\r'; }

url="$(field "$1" url)"
file="${url##*/}"
tag="$(basename "$(dirname "$url")")"
mkdir -p "$out"
gh release download "$tag" --repo "$(cut -d/ -f4,5 <<<"$url")" --pattern "$file" --dir "$out" --clobber
echo "$(field "$1" sha256)  $out/$file" | sha256sum -c -

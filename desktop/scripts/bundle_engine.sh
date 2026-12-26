#!/usr/bin/env bash
# Optional helper for fully self-contained builds: puts the engine version pinned in
# desktop/engine/manifest.json into desktop/src-tauri/resources/ollama/.
set -euo pipefail

DESKTOP="$(cd "$(dirname "$0")/.." && pwd)"
DEST="$DESKTOP/src-tauri/resources/ollama"

case "$(uname -s)-$(uname -m)" in
  Darwin-*) KEY=macos ;;
  Linux-aarch64 | Linux-arm64) KEY=linux-aarch64 ;;
  Linux-*) KEY=linux-x86_64 ;;
  *) echo "Run this script on macOS or Linux." >&2; exit 1 ;;
esac

read -r URL SHA < <(python3 -c 'import json, sys
a = json.load(open(sys.argv[1]))["assets"][sys.argv[2]]
print(a["url"], a["sha256"])' "$DESKTOP/engine/manifest.json" "$KEY")

TMP="$(mktemp -d)"
trap 'rm -rf "$TMP"' EXIT
FILE="$TMP/$(basename "$URL")"
echo "Downloading $URL"
curl -fL "$URL" -o "$FILE"
echo "$SHA  $FILE" | shasum -a 256 -c -

mkdir -p "$DEST"
case "$FILE" in
  *.tar.zst) zstd -dc "$FILE" | tar -xf - -C "$DEST" ;;
  *) tar -xzf "$FILE" -C "$DEST" ;;
esac
echo "Done: $DEST"

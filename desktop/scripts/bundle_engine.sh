#!/usr/bin/env bash
# Optional helper for full self-contained / Microsoft Store builds:
# Downloads the official MIT-licensed portable Ollama runtime into
# desktop/src-tauri/resources/ollama/ so LikarDesk ships with the engine bundled.
set -euo pipefail

DEST="$(cd "$(dirname "$0")/.." && pwd)/src-tauri/resources/ollama"
mkdir -p "$DEST"

OS="$(uname -s)"
ARCH="$(uname -m)"

if [[ "$OS" == "Darwin" ]]; then
  URL="https://github.com/ollama/ollama/releases/latest/download/ollama-darwin.tgz"
  echo "Downloading macOS portable engine ($URL)..."
  curl -fL "$URL" -o "$DEST/engine.tgz"
  tar -xzf "$DEST/engine.tgz" -C "$DEST"
  rm -f "$DEST/engine.tgz"
  chmod +x "$DEST/ollama"
elif [[ "$OS" == "Linux" ]]; then
  if [[ "$ARCH" == "aarch64" || "$ARCH" == "arm64" ]]; then
    URL="https://github.com/ollama/ollama/releases/latest/download/ollama-linux-arm64.tar.zst"
  else
    URL="https://github.com/ollama/ollama/releases/latest/download/ollama-linux-amd64.tar.zst"
  fi
  echo "Downloading Linux portable engine ($URL)..."
  curl -fL "$URL" -o "$DEST/engine.tar.zst"
  tar --zstd -xf "$DEST/engine.tar.zst" -C "$DEST"
  rm -f "$DEST/engine.tar.zst"
  chmod +x "$DEST/bin/ollama"
else
  echo "On Windows, download ollama-windows-amd64.zip from https://github.com/ollama/ollama/releases/latest into $DEST"
  exit 1
fi

echo "Done! Portable engine unpacked into: $DEST"

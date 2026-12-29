#!/usr/bin/env python3
"""Starts the installed app on a clean Linux and uses it the way a physician does.

Needs a display (xvfb), a window manager, wmctrl and WebKitWebDriver. Runs inside a
throwaway container, see .github/workflows/linux.yml.

  python3 check_app.py likardesk --out report
  python3 check_app.py LikarDesk.AppImage --out report --window-only
"""
import argparse
import base64
import json
import os
import pathlib
import shutil
import subprocess
import sys
import time
import urllib.request

DESKTOP = pathlib.Path(__file__).resolve().parent.parent
TITLE = json.loads((DESKTOP / "src-tauri/tauri.conf.json").read_text())["app"]["windows"][0]["title"]
VERSION = json.loads((DESKTOP / "engine/manifest.json").read_text())["ollama_version"].lstrip("v")
ENGINE = "http://127.0.0.1:18434"
DRIVER = "http://127.0.0.1:4445"
TEST_MODEL = "all-minilm"  # ~46 MB, enough to prove that models can be stored and run


def request(url, body=None, method=None, timeout=120):
    data = None if body is None else json.dumps(body).encode()
    req = urllib.request.Request(url, data, {"Content-Type": "application/json"}, method=method)
    with urllib.request.urlopen(req, timeout=timeout) as r:
        return json.loads(r.read() or b"null")


def wait_until(what, seconds, check):
    deadline = time.time() + seconds
    error = None
    while time.time() < deadline:
        try:
            if value := check():
                print("OK:", what, flush=True)
                return value
        except Exception as e:  # not ready yet
            error = e
        time.sleep(0.5)
    sys.exit(f"Did not happen within {seconds} s: {what} ({error})")


def running(name):
    return subprocess.run(["pgrep", "-x", name], capture_output=True).returncode == 0


def window_open():
    return TITLE in subprocess.run(["wmctrl", "-l"], capture_output=True, text=True).stdout


def welcome_visible(path):
    """Reads the text on a picture of the screen: a window can open and stay blank."""
    subprocess.run(["import", "-window", "root", str(path)], check=True)
    text = subprocess.run(["tesseract", str(path), "-"], capture_output=True, text=True, check=True).stdout
    lines = [line.strip() for line in text.splitlines() if line.strip()]
    if any("Welcome to" in line for line in lines):
        print("On the screen:", " | ".join(lines[:12]), flush=True)
        return True
    return False


class Page:
    """The app window, driven over WebDriver."""

    def __init__(self, binary):
        options = {"webkitgtk:browserOptions": {"binary": binary, "args": []}}
        reply = request(f"{DRIVER}/session", {"capabilities": {"alwaysMatch": options}})
        self.url = f"{DRIVER}/session/{reply['value']['sessionId']}"

    def run(self, script):
        return request(f"{self.url}/execute/sync", {"script": script, "args": []})["value"]

    def screenshot(self, path):
        path.write_bytes(base64.b64decode(request(f"{self.url}/screenshot")["value"]))


def main():
    ap = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    ap.add_argument("binary")
    ap.add_argument("--out", type=pathlib.Path, required=True)
    ap.add_argument("--window-only", action="store_true", help="do not install the engine")
    args = ap.parse_args()
    args.out.mkdir(parents=True, exist_ok=True)
    binary = shutil.which(args.binary) or sys.exit(f"Not found: {args.binary}")
    binary = os.path.abspath(binary)

    if args.window_only:
        app = subprocess.Popen([binary])
        wait_until("the window opens with the right title", 60, window_open)
        wait_until("the window shows the interface", 30, lambda: welcome_visible(args.out / "screen.png"))
        if app.poll() is not None:
            sys.exit("The app stopped by itself")
    else:
        env = dict(os.environ, TAURI_WEBVIEW_AUTOMATION="true")
        subprocess.Popen(["WebKitWebDriver", "--port=4445"], env=env)
        wait_until("the test driver is ready", 20, lambda: request(f"{DRIVER}/status"))
        page = Page(binary)
        wait_until("the window opens with the right title", 60, window_open)
        button = "document.getElementById('btn-install-engine')"
        wait_until("the app offers to install the engine", 60,
                   lambda: page.run(f"return !{button}.hidden && {button}.textContent"))
        wait_until("the window shows the interface", 30, lambda: welcome_visible(args.out / "screen.png"))

        page.run(f"{button}.click()")
        banner = "(b => !b.hidden && b.textContent)(document.getElementById('global-banner'))"
        message = wait_until("the engine installation ends", 900, lambda: page.run(f"return {banner}"))
        page.screenshot(args.out / "engine.png")
        print("The app says:", message)
        version = wait_until("the engine answers", 60, lambda: request(f"{ENGINE}/api/version"))["version"]
        if version != VERSION:
            sys.exit(f"Engine {version} instead of {VERSION}")
        request(f"{ENGINE}/api/pull", {"model": TEST_MODEL, "stream": False}, timeout=300)
        reply = request(f"{ENGINE}/api/embed", {"model": TEST_MODEL, "input": "fever in children"})
        if len(reply["embeddings"][0]) < 100:
            sys.exit("The model returned no result")
        print("OK: a model downloads, starts and answers")

    subprocess.run(["wmctrl", "-c", TITLE], check=True)
    wait_until("the engine stops with the app", 30, lambda: not running("ollama") and not running("likardesk"))
    data = pathlib.Path.home() / ".local/share/org.likardesk.desktop"
    size = subprocess.run(["du", "-sh", data], capture_output=True, text=True).stdout.split()
    print("Data folder:", data, size[0] if size else "missing")


if __name__ == "__main__":
    main()

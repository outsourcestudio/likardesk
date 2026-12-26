#!/usr/bin/env python3
"""Repackages the official Ollama release for LikarDesk.

NVIDIA (CUDA) libraries are almost all of the official download, and most physicians'
computers have no NVIDIA card. This script splits one official archive into:

  likardesk-engine-<platform>.tar.gz         everything except CUDA
  likardesk-engine-<platform>-nvidia.tar.gz  CUDA only, an optional download in the app

Files are copied byte for byte. The official archive must match upstream.json, otherwise
nothing is produced. Needs Python 3.9+ and, for Linux archives, the `zstd` command.

  python3 repackage.py linux-x86_64 --out dist --base-url https://github.com/<org>/<repo>/releases/download/engine-v0.40.26
"""
import argparse
import gzip
import hashlib
import io
import json
import pathlib
import re
import subprocess
import sys
import tarfile
import urllib.request
import zipfile

HERE = pathlib.Path(__file__).resolve().parent
UPSTREAM = json.loads((HERE / "upstream.json").read_text())
CUDA = re.compile(r"(^|/)(mlx_)?cuda[^/]*/", re.I)


def sha256(path):
    h = hashlib.sha256()
    with open(path, "rb") as f:
        while block := f.read(1 << 20):
            h.update(block)
    return h.hexdigest()


def fetch(platform, cache):
    info = UPSTREAM["files"][platform]
    path = cache / info["name"]
    if not path.exists():
        url = f"https://github.com/ollama/ollama/releases/download/{UPSTREAM['ollama_version']}/{info['name']}"
        print("Downloading", url, flush=True)
        tmp = path.with_suffix(".part")
        with urllib.request.urlopen(url) as r, open(tmp, "wb") as f:
            while block := r.read(1 << 20):
                f.write(block)
        tmp.rename(path)
    actual = sha256(path)
    if actual != info["sha256"]:
        path.unlink()
        sys.exit(f"{info['name']}: SHA-256 is {actual}, expected {info['sha256']}. Stopped.")
    print("Verified", info["name"], flush=True)
    return path


def entries(archive):
    """Yields (TarInfo, file object or None) without unpacking to disk."""
    if archive.suffix == ".zip":
        with zipfile.ZipFile(archive) as z:
            for item in z.infolist():
                if item.is_dir():
                    continue
                info = tarfile.TarInfo(item.filename.replace("\\", "/"))
                info.size = item.file_size
                info.mode = 0o755
                with z.open(item) as f:
                    yield info, f
        return
    proc = subprocess.Popen(["zstd", "-dc", str(archive)], stdout=subprocess.PIPE)
    with tarfile.open(fileobj=proc.stdout, mode="r|") as t:
        for info in t:
            yield info, (t.extractfile(info) if info.isfile() else None)
    if proc.wait() != 0:
        sys.exit("zstd failed")


class Package:
    """Reproducible .tar.gz: the same input always gives the same SHA-256."""

    def __init__(self, path):
        self.path = path
        self.count = 0
        self.raw = open(path, "wb")
        self.gz = gzip.GzipFile(filename="", fileobj=self.raw, mode="wb", compresslevel=6, mtime=0)
        self.tar = tarfile.open(fileobj=self.gz, mode="w|", format=tarfile.GNU_FORMAT)

    def add(self, info, data):
        info.mtime = info.uid = info.gid = 0
        info.uname = info.gname = ""
        info.pax_headers = {}
        self.tar.addfile(info, data)
        self.count += not info.isdir()

    def close(self):
        self.tar.close()
        self.gz.close()
        self.raw.close()


def asset(path, base_url):
    return {
        "url": f"{base_url}/{path.name}",
        "sha256": sha256(path),
        "size_mb": max(1, round(path.stat().st_size / 1_048_576)),
    }


def main():
    ap = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    ap.add_argument("platform", choices=UPSTREAM["files"])
    ap.add_argument("--out", type=pathlib.Path, required=True)
    ap.add_argument("--base-url", required=True)
    ap.add_argument("--cache", type=pathlib.Path, help="where to keep the official archive")
    ap.add_argument("--skip-nvidia", action="store_true", help="do not write the NVIDIA package")
    args = ap.parse_args()
    args.out.mkdir(parents=True, exist_ok=True)
    cache = args.cache or args.out
    cache.mkdir(parents=True, exist_ok=True)

    source = fetch(args.platform, cache)
    base = args.out / f"likardesk-engine-{args.platform}.tar.gz"
    nvidia = args.out / f"likardesk-engine-{args.platform}-nvidia.tar.gz"
    main_pkg = Package(base)
    cuda_pkg = None if args.skip_nvidia else Package(nvidia)
    for info, data in entries(source):
        if not CUDA.search(info.name + ("/" if info.isdir() else "")):
            main_pkg.add(info, data)
        elif cuda_pkg:
            cuda_pkg.add(info, data)

    licence = (HERE / "LICENSE.ollama").read_bytes()
    info = tarfile.TarInfo("LICENSE.ollama")
    info.size, info.mode = len(licence), 0o644
    main_pkg.add(info, io.BytesIO(licence))
    main_pkg.close()

    result = {"platform": args.platform, "asset": asset(base, args.base_url)}
    if cuda_pkg:
        cuda_pkg.close()
        if cuda_pkg.count:
            result["nvidia"] = asset(nvidia, args.base_url)
        else:
            nvidia.unlink()
    (args.out / f"{args.platform}.json").write_text(json.dumps(result, indent=2) + "\n")
    print(json.dumps(result, indent=2))


if __name__ == "__main__":
    main()

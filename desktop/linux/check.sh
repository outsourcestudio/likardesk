#!/usr/bin/env bash
# Installs the package on a clean system and checks the app. Run as root in a container:
#   check.sh deb|appimage FILE OUT [--window-only]
set -euo pipefail
KIND="$1" FILE="$(realpath "$2")" OUT="$3"; shift 3
HERE="$(cd "$(dirname "$0")" && pwd)"

if command -v apt-get >/dev/null; then
  export DEBIAN_FRONTEND=noninteractive
  apt-get update -qq
  # The package first and alone, so that only its own dependencies are there to help it
  if [ "$KIND" = deb ]; then apt-get install -y -qq --no-install-recommends "$FILE" >/dev/null; fi
  if command -v zstd >/dev/null; then echo "zstd is present"; else echo "zstd is absent"; fi
  apt-get install -y -qq --no-install-recommends ca-certificates python3 procps xvfb xauth openbox wmctrl \
    imagemagick dbus-x11 webkit2gtk-driver fonts-dejavu-core tesseract-ocr tesseract-ocr-eng >/dev/null
else
  # libglvnd-gles comes with every Fedora desktop, but not with the container
  dnf install -y -q python3 procps-ng xorg-x11-server-Xvfb xorg-x11-xauth openbox wmctrl ImageMagick \
    dbus-x11 dejavu-sans-fonts tesseract mesa-libGL mesa-libEGL mesa-libgbm mesa-dri-drivers libglvnd-gles >/dev/null 2>&1
fi

if [ "$KIND" = deb ]; then
  APP=likardesk
else
  install -m 755 "$FILE" /tmp/LikarDesk.AppImage
  APP=/tmp/LikarDesk.AppImage
  export APPIMAGE_EXTRACT_AND_RUN=1 # containers have no FUSE
  # Old copies of these next to a new graphics driver are the usual cause of a blank window
  (cd /tmp && ./LikarDesk.AppImage --appimage-extract >/dev/null
   echo "Graphics libraries inside:"; find squashfs-root/ -name 'libwayland*' -o -name 'libEGL*' -o -name 'libGL*' -o -name 'libgbm*' -o -name 'libdrm*'
   echo "Start settings:"; grep -rhs 'GDK_BACKEND\|WEBKIT_\|LD_LIBRARY_PATH' squashfs-root/apprun-hooks squashfs-root/AppRun || true
   rm -rf squashfs-root)
fi

export LANG=C.UTF-8
xvfb-run -a -s "-screen 0 1440x900x24" dbus-run-session -- bash -c \
  'openbox & sleep 1; python3 "$@"' _ "$HERE/check_app.py" "$APP" --out "$OUT" "$@"

if [ "$KIND" = deb ]; then
  apt-get remove -y -qq likar-desk >/dev/null
  if command -v likardesk >/dev/null; then echo "The app is still there after removal"; exit 1; fi
  echo "OK: the package is removed"
fi

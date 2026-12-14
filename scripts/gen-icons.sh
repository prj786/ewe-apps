#!/usr/bin/env bash
# PNGs from the SVG app icons: the hicolor sizes the package installs. The apps (libewe)
# have no icons of their own: on Wayland the compositor finds an app's icon through its
# desktop entry (app id = binary = StartupWMClass).
set -euo pipefail
cd "$(dirname "$0")/.."
command -v rsvg-convert >/dev/null || { echo "rsvg-convert (librsvg) is needed" >&2; exit 1; }
for id in ewe-files-app ewe-player ewe-viewer; do
  svg="packaging/icons/$id.svg"
  for s in 32 48 64 128 256 512; do
    out="packaging/icons/hicolor/${s}x${s}/apps"
    mkdir -p "$out"
    rsvg-convert -w "$s" -h "$s" "$svg" -o "$out/$id.png"
  done
done
echo "icons written"

#!/usr/bin/env bash
# The reference beside the port, one PNG per scene and theme: <ref>/<x>.png left,
# <new>/<x>.png right, at half size, into <out>/side-<x>.png (ImageMagick).
#
#   scripts/player-side.sh <ref-dir> <new-dir> <out-dir> [scene-theme…]   # none = every pair
set -euo pipefail
ref=$1; new=$2; out=$3; shift 3
mkdir -p "$out"
names=("$@")
if [ ${#names[@]} -eq 0 ]; then
  for f in "$new"/*.png; do n=$(basename "$f" .png); [ -f "$ref/$n.png" ] && names+=("$n"); done
fi
for n in "${names[@]}"; do
  magick "$ref/$n.png" "$new/$n.png" -resize 50% -background '#808080' -splice 4x0 +append -chop 4x0 "$out/side-$n.png"
  echo "$out/side-$n.png"
done

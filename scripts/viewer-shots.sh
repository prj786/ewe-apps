#!/usr/bin/env bash
# Shoot every scene of scripts/viewer-scenes.md (or the ones named) in both themes.
#
#   scripts/viewer-shots.sh <binary> <fixture-home> <theme-root> <out-dir> [scene…]
#
# <theme-root> holds theme-dark/ and theme-light/ (XDG_CONFIG_HOME dirs with
# quickshell/theme-tokens.json); shots land in <out-dir>/<scene>-<theme>.png, memory and
# logs in <out-dir>/<scene>-<theme>.png.log / .mem. NEW=1 adds `--shot=<scene>` (the
# libewe port). Runs scripts/shot.sh: headless cage, a private session bus, HOME=<fixture>.
set -euo pipefail
bin=$1; home=$2; themes=$3; out=$4; shift 4
here=$(cd "$(dirname "$0")" && pwd)
mkdir -p "$out"
want=" $* "
while IFS='|' read -r _ scene args wait _; do
  scene=$(echo "$scene" | xargs); args=$(echo "$args" | xargs); wait=$(echo "$wait" | xargs)
  [ -z "$scene" ] || [ "$scene" = scene ] || [[ "$scene" == ---* ]] && continue
  [ $# -gt 0 ] && [[ "$want" != *" $scene "* ]] && continue
  argv=()
  for a in $args; do
    if [[ "$a" == --* ]]; then argv+=("$a"); else argv+=("$home/Documents/$a"); fi
  done
  [ -n "${NEW:-}" ] && argv=("--shot=$scene" "${argv[@]}")
  for v in dark light; do
    rm -rf "$home/.local/share/ewe-viewer" "$home/.local/state/ewe-viewer-next" "$home/.local/share/ewe-viewer-next"
    HOME="$home" SHOT_WAIT="${wait:-2.5}" "$here/shot.sh" "$bin" "$themes/theme-$v" "$out/$scene-$v.png" \
      ${argv[@]+"${argv[@]}"} > "$out/$scene-$v.mem" 2>&1 || echo "failed: $scene-$v"
  done
done < <(grep '^| ' "$here/viewer-scenes.md")

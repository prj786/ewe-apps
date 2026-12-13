#!/usr/bin/env bash
# ewe Player's screenshots, both themes, every scene of scripts/player-scenes.md — for the
# Tauri 0.8.1 (the reference) and the libewe port alike: both take the same flags.
#
#   scripts/player-shots.sh <binary> <out-dir> [scene…]     # no scene = all of them
#
# Needs $PLAYER_SHOTS (a folder) with home/ (scripts/player-fixture.sh) and theme-dark/,
# theme-light/ (ewe-theme build, see AGENTS.md "Verify"). Every shot gets a fresh copy of
# home/ (prefs and positions never leak between scenes), runs in headless cage under its
# own bus (scripts/shot.sh) with every audio sink ranked out: nothing is heard.
# THEMES="dark" shoots one theme; SHOT_WAIT is per scene (music scenes wait for the scan).
set -euo pipefail
bin=$1; out=$2; shift 2
base=${PLAYER_SHOTS:?set PLAYER_SHOTS to the folder with home/ and theme-*/}
repo=$(cd "$(dirname "$0")/.." && pwd)
mkdir -p "$out"
v="'{H}/Videos/Sunrise Timelapse.mp4'"
two="'{H}/Videos/Two Languages.mkv'"
RANKS=pulsesink:NONE,alsasink:NONE,pipewiresink:NONE,jackaudiosink:NONE,oss4sink:NONE,osssink:NONE,openalsink:NONE

# scene → "wait|args" ({H} is the shot's home; quoted for eval)
declare -A S=(
  [start]="2.5|"
  [controls]="3|$v --scene=controls"
  [paused]="3|$v --scene=paused"
  [subs]="4|$v --scene=subs"
  [subs-menu]="3|$v --scene=subs-menu"
  [subs-encoding]="4|$v --scene=subs-encoding"
  [audio-menu]="3|$two --scene=audio-menu"
  # 0.8.1 draws the panel only after ~5 s (its first shots at 3 s had none)
  [playlist]="7|$v --scene=playlist"
  [playlist-w500]="7|$v --scene=playlist --shot-width=500"
  [mini]="3.5|$v --scene=mini"
  [m3u]="3|'{H}/Videos/Evening.m3u' --scene=controls"
  [error]="4|'{H}/Videos/Broken.mp4'"
  [music-albums]="4|--scene=music-albums"
  [music-album]="4|--scene=music-album"
  [music-songs]="4|--scene=music-songs"
  [music-now]="4|--scene=music-now"
  [music-playing]="5|--scene=music-playing"
  [music-w720]="4|--scene=music-albums --shot-width=720"
  [music-w520]="4|--scene=music-albums --shot-width=520"
  [music-w420]="4|--scene=music-playing --shot-width=420"
  [bar-w560]="3|$v --scene=controls --shot-width=560"
  [bar-w470]="3|$v --scene=controls --shot-width=470"
  [bar-w370]="3|$v --scene=controls --shot-width=370"
  [bar-w300]="3|$v --scene=controls --shot-width=300"
  # the port's own (0.8.1 reached these only by hand)
  [url]="2.5|--scene=url"
  [app-menu]="2.5|--scene=app-menu"
  [more]="3|$v --scene=more"
  [fill]="3|$v --scene=fill"
  [zoom]="3|$v --scene=zoom"
  [drop]="2.5|--scene=drop"
)
ORDER=(start controls subs subs-menu subs-encoding audio-menu playlist mini m3u error
  music-albums music-album music-songs music-now music-playing music-w720 music-w520 music-w420
  bar-w560 bar-w470 bar-w370 bar-w300)
[ $# -gt 0 ] && ORDER=("$@")

# a warm music index in the base home: the first launch scans (the scenes then wait less)
if [ ! -f "$base/home/.cache/ewe-player/music-index.json" ]; then
  HOME="$base/home" SHOT_WAIT=8 GST_PLUGIN_FEATURE_RANK="$RANKS" "$repo/scripts/shot.sh" "$bin" "$base/theme-dark" "$out/.warm.png" --scene=music-albums >/dev/null 2>&1 || true
  rm -f "$out/.warm.png" "$out/.warm.png.log"
fi

for scene in "${ORDER[@]}"; do
  spec=${S[$scene]:-}
  [ -n "$spec" ] || { echo "no scene $scene" >&2; continue; }
  wait=${spec%%|*}; args=${spec#*|}
  for theme in ${THEMES:-dark light}; do
    h=$(mktemp -d "${TMPDIR:-/tmp}/player-shot-home.XXXXXX")
    cp -a "$base/home/." "$h/"
    eval "set -- ${args//\{H\}/$h}"
    HOME="$h" SHOT_WAIT="$wait" GST_PLUGIN_FEATURE_RANK="$RANKS" EWE_PLAYER_AUDIO=fake \
      "$repo/scripts/shot.sh" "$bin" "$base/theme-$theme" "$out/$scene-$theme.png" "$@" \
      | grep -E '^shot:|total' | tr '\n' ' '
    echo
    rm -rf "$h"
  done
done

#!/usr/bin/env bash
# ewe Player's playback cost, measured the spike's way (docs/SPIKE-PLAYER.md): headless
# cage on the GPU (wlroots gles2: linux-dmabuf, so VA frames reach the compositor with
# no copy), its own runtime dir and session bus, no audio server, every audio sink
# ranked out (nothing is heard), HOME = the fixture.
#
#   scripts/player-measure.sh <binary> <file> [seconds=6] [warm-up=3] [app args…]
#
# No scene: the bar hides 2.5 s after the start (no pointer in cage), as when someone
# watches. `--scene=controls` keeps it up (the clock redrawn 4× a second).
#
# Prints one line: the process tree's CPU (% of one core, utime+stime over the window),
# the main (UI) thread's, PSS at the end (kB, the app and every child), cage's CPU, and
# for the libewe port the video sink's frames rendered / dropped in the window
# (EWE_PLAYER_BENCH=1 lines in the app's log). The Tauri Player is ewe-player +
# WebKitWebProcess + WebKitNetworkProcess (+ helpers); its frames are not readable.
# Needs $PLAYER_SHOTS/home and $PLAYER_SHOTS/theme-dark (scripts/player-shots.sh).
set -euo pipefail
bin=$1; file=$2; secs=${3:-6}; warm=${4:-3}
shift 2; [ $# -gt 0 ] && shift; [ $# -gt 0 ] && shift
base=${PLAYER_SHOTS:?set PLAYER_SHOTS}
rt=$(mktemp -d "${XDG_RUNTIME_DIR:-/tmp}/ewe-measure.XXXXXX")
chmod 700 "$rt"
h=$(mktemp -d "${TMPDIR:-/tmp}/player-measure-home.XXXXXX")
cp -a "$base/home/." "$h/"
cleanup() {
  for m in "$rt/doc" "$rt/gvfs"; do fusermount3 -uz "$m" 2>/dev/null || true; done
  rm -rf "$rt" "$h" 2>/dev/null || true
}
trap cleanup EXIT
ranks=pulsesink:NONE,alsasink:NONE,pipewiresink:NONE,jackaudiosink:NONE,oss4sink:NONE,osssink:NONE,openalsink:NONE
inner='
log=$OUT_LOG
"$0" "$@" > "$log" 2>&1 &
app=$!
sleep "$WARM"
tree() { echo "$1"; for c in $(pgrep -P "$1"); do tree "$c"; done; }
ticks() { local t=0; for p in $(tree "$app"); do [ -r /proc/$p/stat ] && t=$((t + $(awk "{print \$14+\$15}" /proc/$p/stat))); done; echo $t; }
ui() { awk "{print \$14+\$15}" /proc/$app/task/$app/stat; }
cage0=$(awk "{print \$14+\$15}" /proc/$PPID/stat); t0=$(ticks); u0=$(ui); w0=$(date +%s.%N)
b0=$(grep "^bench " "$log" | tail -1 || true)
sleep "$SECS"
cage1=$(awk "{print \$14+\$15}" /proc/$PPID/stat); t1=$(ticks); u1=$(ui); w1=$(date +%s.%N)
b1=$(grep "^bench " "$log" | tail -1 || true)
pss=0; for p in $(tree "$app"); do [ -r /proc/$p/smaps_rollup ] && pss=$((pss + $(awk "/^Pss:/ {print \$2}" /proc/$p/smaps_rollup))); done
hz=$(getconf CLK_TCK)
awk -v a=$t0 -v b=$t1 -v ua=$u0 -v ub=$u1 -v ca=$cage0 -v cb=$cage1 -v s=$w0 -v e=$w1 -v hz=$hz -v pss=$pss -v b0="$b0" -v b1="$b1" "BEGIN{
  wall=e-s; printf \"cpu=%.1f%% ui=%.1f%% cage=%.1f%% pss=%dkB wall=%.1fs\", 100*(b-a)/hz/wall, 100*(ub-ua)/hz/wall, 100*(cb-ca)/hz/wall, pss, wall
  if (b1 != \"\") { split(b0,x,/[ =]/); split(b1,y,/[ =]/); printf \" frames=%d dropped=%d\", y[5]-x[5], y[7]-x[7] }
  printf \"\\n\" }"
kill $app 2>/dev/null; wait $app 2>/dev/null || true
'
env -i HOME="$h" PATH="$PATH" XDG_RUNTIME_DIR="$rt" XDG_CONFIG_HOME="$base/theme-dark" WLR_BACKENDS=headless \
  WLR_RENDERER="${WLR_RENDERER:-gles2}" WLR_LIBINPUT_NO_DEVICES=1 WLR_HEADLESS_OUTPUTS=1 LANG=C.UTF-8 \
  GST_PLUGIN_FEATURE_RANK="$ranks" EWE_PLAYER_AUDIO=fake EWE_PLAYER_BENCH=1 GIO_USE_VFS=local \
  ${ICED_BACKEND:+ICED_BACKEND=$ICED_BACKEND} SECS="$secs" WARM="$warm" OUT_LOG="${OUT_LOG:-$rt/app.log}" \
  dbus-run-session -- cage -- bash -c "$inner" "$bin" "$file" "$@" 2>/dev/null | grep "^cpu="

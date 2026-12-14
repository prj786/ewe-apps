#!/usr/bin/env bash
# A throwaway HOME for ewe Player's shots, tests and measurements (both the Tauri
# 0.8.1 and the libewe port): a small music library, test videos with subtitles
# (sidecars in several encodings + one embedded) and two audio tracks, a broken
# file, a playlist, and recently-used.xbel entries for the start screen.
#
#   scripts/player-fixture.sh <home>          # makes <home> (media cached in apps/player-native/media)
#
# The media is generated once with ffmpeg (testsrc2 + sine tones, short and small)
# into apps/player-native/media/ (git-ignored) and copied into <home> by reflink.
# Measurement clips (1080p60 H.264, 2160p30 HEVC) are made with VA-API when the box
# has it (`bench/`), else with libx264/libx265 at a low preset.
set -euo pipefail
home=${1:?usage: player-fixture.sh <home>}
repo=$(cd "$(dirname "$0")/.." && pwd)
cache=$repo/apps/player-native/media
mkdir -p "$cache/videos" "$cache/music" "$cache/bench" "$home"
ff() { ffmpeg -hide_banner -loglevel error -y -threads 2 "$@"; }

# --- videos ------------------------------------------------------------------------
v=$cache/videos
# 75 s so a saved position is worth resuming (> 60 s); small: 640×360 at a low rate
[ -f "$v/Sunrise Timelapse.mp4" ] || ff -f lavfi -i "testsrc2=size=1280x720:rate=30:duration=75" \
  -f lavfi -i "sine=frequency=440:duration=75" -c:v libx264 -preset veryfast -crf 34 -pix_fmt yuv420p \
  -c:a aac -b:a 64k -metadata title="Sunrise Timelapse" "$v/Sunrise Timelapse.mp4"
cat > "$v/Sunrise Timelapse.srt" <<'EOF'
1
00:00:00,500 --> 00:00:30,000
The sun comes up over the hills

2
00:00:30,500 --> 00:01:10,000
<i>A second line</i>, still the sun

EOF
# the same in Russian, Windows-1251 (the encoding menu reads it right)
printf '1\n00:00:00,500 --> 00:00:30,000\nСолнце встаёт над холмами\n\n2\n00:00:30,500 --> 00:01:10,000\nВторая строка\n\n' \
  | iconv -f UTF-8 -t CP1251 > "$v/Sunrise Timelapse.ru.srt"
# two audio tracks (English, Russian commentary) and an embedded English subtitle
[ -f "$v/Two Languages.mkv" ] || ff -f lavfi -i "testsrc2=size=1280x720:rate=30:duration=40" \
  -f lavfi -i "sine=frequency=440:duration=40" -f lavfi -i "sine=frequency=660:duration=40" \
  -i "$v/Sunrise Timelapse.srt" -map 0:v -map 1:a -map 2:a -map 3:s \
  -c:v libx264 -preset veryfast -crf 34 -pix_fmt yuv420p -c:a aac -b:a 64k -c:s srt \
  -metadata:s:a:0 language=eng -metadata:s:a:0 title=English \
  -metadata:s:a:1 language=rus -metadata:s:a:1 title=Commentary \
  -metadata:s:s:0 language=eng "$v/Two Languages.mkv"
[ -f "$v/Ocean Waves.webm" ] || ff -f lavfi -i "testsrc2=size=960x540:rate=30:duration=20" \
  -f lavfi -i "sine=frequency=330:duration=20" -c:v libvpx-vp9 -deadline realtime -cpu-used 8 -b:v 400k \
  -c:a libopus -b:a 48k "$v/Ocean Waves.webm"
# not a video at all: the "Cannot play" page
[ -f "$v/Broken.mp4" ] || head -c 65536 /dev/urandom > "$v/Broken.mp4"

# --- music: three artists, four albums, covers embedded or beside the files ----------
m=$cache/music
song() { # dir file title artist album track album_artist year freq [cover]
  local dir=$m/$1 out=$m/$1/$2
  mkdir -p "$dir"
  [ -f "$out" ] && return 0
  local cover=${10:-}
  local args=(-f lavfi -i "sine=frequency=$9:duration=30")
  if [ -n "$cover" ]; then args+=(-i "$cover" -map 0:a -map 1:v -c:v copy -disposition:v attached_pic); fi
  ff "${args[@]}" -metadata title="$3" -metadata artist="$4" -metadata album="$5" -metadata track="$6" \
    -metadata album_artist="$7" -metadata date="$8" "$out"
}
cover() { # name lavfi-source
  [ -f "$m/$1.png" ] || ff -f lavfi -i "$2" -frames:v 1 -pix_fmt rgb24 "$m/$1.png"
}
cover blue "gradients=size=400x400:c0=0x1e3a8a:c1=0x60a5fa:seed=3"
cover amber "gradients=size=400x400:c0=0x92400e:c1=0xfcd34d:seed=7"
cover green "gradients=size=400x400:c0=0x14532d:c1=0x86efac:seed=11"
song "The Quiet Hours/Night Drive" "01 Night Drive.mp3" "Night Drive" "The Quiet Hours" "Night Drive" 1 "The Quiet Hours" 2024 220 "$m/blue.png"
song "The Quiet Hours/Night Drive" "02 City Lights.mp3" "City Lights" "The Quiet Hours" "Night Drive" 2 "The Quiet Hours" 2024 247 "$m/blue.png"
song "The Quiet Hours/Night Drive" "03 Last Train.mp3" "Last Train" "The Quiet Hours" "Night Drive" 3 "The Quiet Hours" 2024 262 "$m/blue.png"
song "The Quiet Hours/Morning" "01 First Light.flac" "First Light" "The Quiet Hours" "Morning" 1 "The Quiet Hours" 2022 294
song "The Quiet Hours/Morning" "02 Coffee.flac" "Coffee" "The Quiet Hours" "Morning" 2 "The Quiet Hours" 2022 330
cp -f "$m/amber.png" "$m/The Quiet Hours/Morning/cover.png"
song "Nino Beridze/Mtebi" "01 Mtebi.ogg" "მთები" "Nino Beridze" "Mtebi" 1 "Nino Beridze" 2023 349
song "Nino Beridze/Mtebi" "02 Tbilisi.ogg" "Tbilisi" "Nino Beridze" "Mtebi" 2 "Nino Beridze" 2023 392
cp -f "$m/green.png" "$m/Nino Beridze/Mtebi/cover.png"
song "Various/Field Recordings" "01 Rain.mp3" "Rain" "Anna Field" "Field Recordings" 1 "Various Artists" 2021 440
song "Various/Field Recordings" "02 Wind.mp3" "Wind" "Leo Marsh" "Field Recordings" 2 "Various Artists" 2021 494
song "Various/Field Recordings" "03 Birds.mp3" "Birds" "Anna Field" "Field Recordings" 3 "Various Artists" 2021 523

# --- measurement clips (VA-API when there is one: fast, light on shared cores) -------
b=$cache/bench
if [ -e /dev/dri/renderD128 ] && ffmpeg -hide_banner -encoders 2>/dev/null | grep -q h264_vaapi; then
  VA=(-vaapi_device /dev/dri/renderD128 -vf 'format=nv12,hwupload')
  [ -f "$b/h264-1080p60.mp4" ] || ff "${VA[@]:0:2}" -f lavfi -i "testsrc2=size=1920x1080:rate=60:duration=20" \
    -f lavfi -i "sine=frequency=440:duration=20" "${VA[@]:2}" -c:v h264_vaapi -b:v 8M -c:a aac -b:a 96k "$b/h264-1080p60.mp4"
  [ -f "$b/hevc-2160p30.mp4" ] || ff "${VA[@]:0:2}" -f lavfi -i "testsrc2=size=3840x2160:rate=30:duration=20" \
    -f lavfi -i "sine=frequency=440:duration=20" "${VA[@]:2}" -c:v hevc_vaapi -b:v 15M -tag:v hvc1 -c:a aac -b:a 96k "$b/hevc-2160p30.mp4"
fi

# --- the home ----------------------------------------------------------------------
mkdir -p "$home/Videos" "$home/Music/Playlists" "$home/Pictures" "$home/.config" "$home/.local/share" "$home/.cache"
cp -a --reflink=auto "$v/." "$home/Videos/"
for d in "The Quiet Hours" "Nino Beridze" "Various"; do cp -a --reflink=auto "$m/$d" "$home/Music/"; done
cat > "$home/Music/Playlists/Road Trip.m3u" <<'EOF'
#EXTM3U
#EXTINF:30,The Quiet Hours - Night Drive
../The Quiet Hours/Night Drive/01 Night Drive.mp3
#EXTINF:30,Nino Beridze - Tbilisi
../Nino Beridze/Mtebi/02 Tbilisi.ogg
EOF
cat > "$home/Videos/Evening.m3u" <<'EOF'
#EXTM3U
#EXTINF:75,Sunrise Timelapse
Sunrise Timelapse.mp4
#EXTINF:20,Ocean Waves
Ocean Waves.webm
EOF
# the start screen's recents: ewe Player's own entries in recently-used.xbel
uri() { python3 -I -c 'import sys,urllib.parse;print("file://"+urllib.parse.quote(sys.argv[1]))' "$1"; }
{
  echo '<?xml version="1.0" encoding="UTF-8"?>'
  echo '<xbel version="1.0" xmlns:bookmark="http://www.freedesktop.org/standards/desktop-bookmarks" xmlns:mime="http://www.freedesktop.org/standards/shared-mime-info">'
  i=0
  for f in "$home/Videos/Sunrise Timelapse.mp4" "$home/Videos/Two Languages.mkv" "$home/Videos/Ocean Waves.webm" \
    "$home/Music/The Quiet Hours/Night Drive/01 Night Drive.mp3"; do
    i=$((i + 1)); t="2026-12-1${i}T10:00:00.000000Z"
    echo "  <bookmark href=\"$(uri "$f")\" added=\"$t\" modified=\"$t\" visited=\"$t\"><info><metadata owner=\"http://freedesktop.org\"><bookmark:applications><bookmark:application name=\"ewe Player\" exec=\"&apos;ewe-player %u&apos;\" modified=\"$t\" count=\"1\"/></bookmark:applications></metadata></info></bookmark>"
  done
  echo '</xbel>'
} > "$home/.local/share/recently-used.xbel"
echo "fixture home: $home"
